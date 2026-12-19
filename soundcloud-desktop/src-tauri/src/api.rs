use crate::{
    oauth,
    session::{self, Session},
};
use reqwest::{Method, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{path::PathBuf, time::Duration};
use tokio::sync::RwLock;

const BASE: &str = "https://api-v2.soundcloud.com";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0 Safari/537.36";

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct UserLite {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub username: String,
    pub avatar_url: Option<String>,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct Format {
    #[serde(default)]
    pub protocol: String,
    #[serde(default)]
    pub mime_type: String,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct Transcoding {
    pub url: String,
    #[serde(default)]
    pub snipped: bool,
    #[serde(default)]
    pub format: Format,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct Media {
    #[serde(default)]
    pub transcodings: Vec<Transcoding>,
}

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct Track {
    pub id: u64,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub duration: u64,
    pub artwork_url: Option<String>,
    pub permalink_url: Option<String>,
    pub user: Option<UserLite>,
    pub genre: Option<String>,
    pub waveform_url: Option<String>,
    pub policy: Option<String>,
    pub playback_count: Option<u64>,
    #[serde(default, skip_serializing)]
    pub media: Option<Media>,
    #[serde(default, skip_serializing)]
    pub track_authorization: Option<String>,
}

impl Track {
    pub fn artist(&self) -> String {
        self.user.as_ref().map(|u| u.username.clone()).unwrap_or_default()
    }
}

#[derive(Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next: Option<String>,
}

#[derive(Serialize)]
pub struct PlaylistLite {
    pub id: u64,
    pub title: String,
    pub artwork_url: Option<String>,
    pub track_count: u64,
    pub author: String,
}

pub struct Stream {
    pub url: String,
    pub hls: bool,
    pub snipped: bool,
}

pub struct Api {
    http: reqwest::Client,
    dir: PathBuf,
    client_id: RwLock<String>,
    session: RwLock<Option<Session>>,
    oauth: RwLock<(String, String)>,
}

fn net_err(e: reqwest::Error) -> String {
    format!("Сетевая ошибка: {e}")
}

fn build_url(path: &str, q: &[(&str, String)], cid: &str) -> Result<Url, String> {
    let raw = if path.starts_with("http") { path.to_string() } else { format!("{BASE}{path}") };
    let mut u = Url::parse(&raw).map_err(|e| e.to_string())?;
    if !u.host_str().map_or(false, |h| h.ends_with("soundcloud.com")) {
        return Err("Недопустимый адрес запроса".into());
    }
    let old: Vec<(String, String)> =
        u.query_pairs().into_owned().filter(|(k, _)| k != "client_id").collect();
    {
        let mut p = u.query_pairs_mut();
        p.clear();
        for (k, v) in &old {
            p.append_pair(k, v);
        }
        for (k, v) in q {
            p.append_pair(k, v);
        }
        p.append_pair("client_id", cid);
    }
    Ok(u)
}

fn tracks_of(v: &Value) -> Vec<Track> {
    let arr = v.get("collection").and_then(|c| c.as_array()).or_else(|| v.as_array());
    let Some(arr) = arr else { return vec![] };
    arr.iter()
        .filter_map(|it| {
            if it.get("playlist").is_some() || it.get("kind").and_then(|k| k.as_str()) == Some("playlist") {
                return None;
            }
            let t = it.get("track").filter(|t| t.is_object()).unwrap_or(it);
            serde_json::from_value::<Track>(t.clone()).ok().filter(|t| t.id != 0 && !t.title.is_empty())
        })
        .collect()
}

fn next_of(v: &Value) -> Option<String> {
    v.get("next_href").and_then(|n| n.as_str()).filter(|s| !s.is_empty()).map(String::from)
}

fn page_of(v: &Value) -> Page<Track> {
    Page { items: tracks_of(v), next: next_of(v) }
}

fn playlists_of(v: &Value) -> Vec<PlaylistLite> {
    let Some(arr) = v.get("collection").and_then(|c| c.as_array()).or_else(|| v.as_array()) else {
        return vec![];
    };
    arr.iter()
        .filter_map(|it| {
            let p = it.get("playlist").filter(|p| p.is_object()).unwrap_or(it);
            let id = p.get("id")?.as_u64()?;
            let title = p.get("title")?.as_str()?.to_string();
            let artwork = p
                .get("artwork_url")
                .and_then(|a| a.as_str())
                .map(String::from)
                .or_else(|| {
                    p.get("tracks")?
                        .as_array()?
                        .iter()
                        .find_map(|t| t.get("artwork_url")?.as_str().map(String::from))
                });
            Some(PlaylistLite {
                id,
                title,
                artwork_url: artwork,
                track_count: p.get("track_count").and_then(|c| c.as_u64()).unwrap_or(0),
                author: p
                    .get("user")
                    .and_then(|u| u.get("username"))
                    .and_then(|n| n.as_str())
                    .unwrap_or("")
                    .to_string(),
            })
        })
        .collect()
}

async fn scrape_client_id(http: &reqwest::Client) -> Result<String, String> {
    let html = http
        .get("https://soundcloud.com")
        .send()
        .await
        .map_err(net_err)?
        .text()
        .await
        .map_err(net_err)?;
    let mut urls: Vec<String> = vec![];
    let mut rest = html.as_str();
    while let Some(i) = rest.find("https://a-v2.sndcdn.com/assets/") {
        let tail = &rest[i..];
        let end = tail.find('"').unwrap_or(tail.len());
        let u = &tail[..end];
        if u.ends_with(".js") {
            urls.push(u.to_string());
        }
        rest = &tail[end..];
    }
    for u in urls.iter().rev() {
        let Ok(resp) = http.get(u).send().await else { continue };
        let Ok(js) = resp.text().await else { continue };
        if let Some(i) = js.find("client_id:\"") {
            let s = &js[i + 11..];
            if let Some(j) = s.find('"') {
                let c = &s[..j];
                if c.len() == 32 && c.chars().all(|ch| ch.is_ascii_alphanumeric()) {
                    return Ok(c.to_string());
                }
            }
        }
    }
    Err("Не удалось получить client_id с soundcloud.com. Проверьте подключение.".into())
}

impl Api {
    pub fn new(dir: PathBuf) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(UA)
            .timeout(Duration::from_secs(60))
            .connect_timeout(Duration::from_secs(10))
            .build()
            .expect("http client");
        let cid = std::fs::read_to_string(dir.join("client_id.txt")).unwrap_or_default().trim().to_string();
        Self {
            http,
            dir,
            client_id: RwLock::new(cid),
            session: RwLock::new(None),
            oauth: RwLock::new((String::new(), String::new())),
        }
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    pub async fn set_session(&self, s: Option<Session>) {
        *self.session.write().await = s;
    }

    pub async fn session(&self) -> Option<Session> {
        self.session.read().await.clone()
    }

    pub async fn set_oauth(&self, id: String, secret: String) {
        *self.oauth.write().await = (id, secret);
    }

    async fn client_id(&self) -> Result<String, String> {
        {
            let g = self.client_id.read().await;
            if !g.is_empty() {
                return Ok(g.clone());
            }
        }
        self.refresh_client_id().await
    }

    async fn refresh_client_id(&self) -> Result<String, String> {
        let cid = scrape_client_id(&self.http).await?;
        *self.client_id.write().await = cid.clone();
        let _ = std::fs::write(self.dir.join("client_id.txt"), &cid);
        Ok(cid)
    }

    async fn token(&self) -> Option<String> {
        let s = self.session.read().await.clone()?;
        if let Some(rt) = s.refresh_token.as_deref() {
            if s.expires_at > 0 && s.expires_at < session::now() + 60 {
                let (id, secret) = self.oauth.read().await.clone();
                if !id.is_empty() {
                    if let Ok(mut n) = oauth::refresh(&self.http, &id, &secret, rt).await {
                        n.user_id = s.user_id;
                        n.username = s.username.clone();
                        n.avatar = s.avatar.clone();
                        let _ = session::save(&n);
                        let tok = n.token.clone();
                        *self.session.write().await = Some(n);
                        return Some(tok);
                    }
                }
            }
        }
        Some(s.token)
    }

    pub async fn request(&self, method: Method, path: &str, q: &[(&str, String)]) -> Result<Value, String> {
        let mut last = String::new();
        for attempt in 0..2 {
            let cid = if attempt == 0 { self.client_id().await? } else { self.refresh_client_id().await? };
            let url = build_url(path, q, &cid)?;
            let mut rb = self.http.request(method.clone(), url).header("Accept", "application/json");
            if let Some(t) = self.token().await {
                rb = rb.header("Authorization", format!("OAuth {t}"));
            }
            let resp = rb.send().await.map_err(net_err)?;
            let code = resp.status().as_u16();
            if code == 401 || code == 403 {
                last = format!("HTTP {code}");
                continue;
            }
            if !resp.status().is_success() {
                return Err(format!("SoundCloud вернул HTTP {code}"));
            }
            let txt = resp.text().await.map_err(net_err)?;
            if txt.trim().is_empty() {
                return Ok(Value::Null);
            }
            return serde_json::from_str(&txt).map_err(|e| format!("Некорректный ответ: {e}"));
        }
        Err(format!("Доступ запрещён ({last}). Возможно, сессия истекла — войдите заново."))
    }

    pub async fn get(&self, path: &str, q: &[(&str, String)]) -> Result<Value, String> {
        self.request(Method::GET, path, q).await
    }

    pub async fn me(&self) -> Result<Value, String> {
        self.get("/me", &[]).await
    }

    pub async fn track(&self, id: u64) -> Result<Track, String> {
        let v = self.get(&format!("/tracks/{id}"), &[]).await?;
        serde_json::from_value(v).map_err(|e| format!("Некорректные данные трека: {e}"))
    }

    pub async fn search(&self, q: &str, offset: u32) -> Result<Page<Track>, String> {
        let v = self
            .get(
                "/search/tracks",
                &[("q", q.to_string()), ("limit", "30".into()), ("offset", offset.to_string())],
            )
            .await?;
        Ok(page_of(&v))
    }

    pub async fn likes(&self, cursor: Option<String>) -> Result<Page<Track>, String> {
        let v = match cursor {
            Some(c) => self.get(&c, &[]).await?,
            None => {
                let uid = self.session().await.map(|s| s.user_id).filter(|i| *i != 0).ok_or("Нужен вход в аккаунт")?;
                self.get(&format!("/users/{uid}/track_likes"), &[("limit", "50".into())]).await?
            }
        };
        Ok(page_of(&v))
    }

    pub async fn feed(&self, cursor: Option<String>) -> Result<Page<Track>, String> {
        let v = match cursor {
            Some(c) => self.get(&c, &[]).await?,
            None => self.get("/stream", &[("limit", "30".into())]).await?,
        };
        Ok(page_of(&v))
    }

    pub async fn charts(&self) -> Result<Page<Track>, String> {
        let v = self
            .get(
                "/charts",
                &[
                    ("kind", "top".into()),
                    ("genre", "soundcloud:genres:all-music".into()),
                    ("limit", "30".into()),
                ],
            )
            .await?;
        Ok(page_of(&v))
    }

    pub async fn history(&self) -> Result<Page<Track>, String> {
        let v = self.get("/me/play-history/tracks", &[("limit", "40".into())]).await?;
        Ok(page_of(&v))
    }

    pub async fn related(&self, id: u64, n: u32) -> Vec<Track> {
        match self.get(&format!("/tracks/{id}/related"), &[("limit", n.to_string())]).await {
            Ok(v) => tracks_of(&v),
            Err(_) => vec![],
        }
    }

    pub async fn playlists(&self) -> Result<Vec<PlaylistLite>, String> {
        let uid = self.session().await.map(|s| s.user_id).filter(|i| *i != 0).ok_or("Нужен вход в аккаунт")?;
        let mut out = match self
            .get(&format!("/users/{uid}/playlists_without_albums"), &[("limit", "50".into())])
            .await
        {
            Ok(v) => playlists_of(&v),
            Err(e) => return Err(e),
        };
        if let Ok(v) = self.get(&format!("/users/{uid}/playlist_likes"), &[("limit", "50".into())]).await {
            for p in playlists_of(&v) {
                if !out.iter().any(|x| x.id == p.id) {
                    out.push(p);
                }
            }
        }
        Ok(out)
    }

    pub async fn hydrate(&self, ids: &[u64]) -> Vec<Track> {
        let mut out = vec![];
        for chunk in ids.chunks(30) {
            let list = chunk.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(",");
            if let Ok(v) = self.get("/tracks", &[("ids", list)]).await {
                out.extend(tracks_of(&v));
            }
        }
        out
    }

    pub async fn playlist_tracks(&self, id: u64) -> Result<Vec<Track>, String> {
        let v = self.get(&format!("/playlists/{id}"), &[]).await?;
        let Some(arr) = v.get("tracks").and_then(|t| t.as_array()) else { return Ok(vec![]) };
        let order: Vec<u64> = arr.iter().filter_map(|t| t.get("id")?.as_u64()).collect();
        let mut have: Vec<Track> = arr
            .iter()
            .filter_map(|t| serde_json::from_value::<Track>(t.clone()).ok())
            .filter(|t| !t.title.is_empty())
            .collect();
        let missing: Vec<u64> = order.iter().copied().filter(|i| !have.iter().any(|t| t.id == *i)).collect();
        if !missing.is_empty() {
            have.extend(self.hydrate(&missing).await);
        }
        let mut sorted = vec![];
        for i in order {
            if let Some(p) = have.iter().position(|t| t.id == i) {
                sorted.push(have.swap_remove(p));
            }
        }
        Ok(sorted)
    }

    pub async fn liked_ids(&self) -> Vec<u64> {
        if let Ok(v) = self.get("/me/track_likes/ids", &[("limit", "5000".into())]).await {
            let arr = v.get("collection").and_then(|c| c.as_array()).or_else(|| v.as_array());
            let ids: Vec<u64> = arr.map(|a| a.iter().filter_map(|x| x.as_u64()).collect()).unwrap_or_default();
            if !ids.is_empty() {
                return ids;
            }
        }
        self.likes(None).await.map(|p| p.items.iter().map(|t| t.id).collect()).unwrap_or_default()
    }

    pub async fn set_like(&self, id: u64, like: bool) -> Result<(), String> {
        let uid = self.session().await.map(|s| s.user_id).filter(|i| *i != 0).ok_or("Нужен вход в аккаунт")?;
        let m = if like { Method::PUT } else { Method::DELETE };
        self.request(m, &format!("/users/{uid}/track_likes/{id}"), &[]).await.map(|_| ())
    }

    /// Выбирает поток, который умеем декодировать (mp3). Полные версии — прогрессивный mp3 128 kbps,
    /// затем HLS mp3; фрагмент (snipped) — только если полной версии нет.
    // TODO(premium): HQ AAC 256 kbps (Go+) идёт как HLS fMP4 — symphonia не читает fMP4, нужен ffmpeg-сайдкар.
    pub async fn stream(&self, t: &Track) -> Result<Stream, String> {
        let m = t.media.as_ref().ok_or("У трека нет данных о потоке")?;
        let find = |proto: &str, snipped: bool| {
            m.transcodings.iter().find(|x| {
                x.format.protocol == proto && x.format.mime_type.starts_with("audio/mpeg") && x.snipped == snipped
            })
        };
        let (tc, hls, snipped) = find("progressive", false)
            .map(|x| (x, false, false))
            .or_else(|| find("hls", false).map(|x| (x, true, false)))
            .or_else(|| find("progressive", true).map(|x| (x, false, true)))
            .or_else(|| find("hls", true).map(|x| (x, true, true)))
            .ok_or("Для этого трека нет потока, который умеет декодировать плеер (только AAC/Opus)")?;
        let mut q: Vec<(&str, String)> = vec![];
        if let Some(a) = &t.track_authorization {
            q.push(("track_authorization", a.clone()));
        }
        let v = self.get(&tc.url, &q).await?;
        let url = v.get("url").and_then(|u| u.as_str()).ok_or("Пустой ответ при получении потока")?.to_string();
        Ok(Stream { url, hls, snipped })
    }
}
