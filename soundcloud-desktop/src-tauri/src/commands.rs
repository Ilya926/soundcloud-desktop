use crate::{
    api::{Page, PlaylistLite, Track},
    oauth, player, session,
    session::Session,
    settings::{self, Settings},
    stream,
    wave::Fb,
    AppState,
};
use serde_json::{json, Value};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

fn cfg(st: &AppState) -> Settings {
    st.settings.lock().map(|s| s.clone()).unwrap_or_default()
}

// ───────── настройки ─────────

#[tauri::command]
pub fn get_settings(st: State<'_, AppState>) -> Settings {
    cfg(&st)
}

#[tauri::command]
pub fn save_settings(st: State<'_, AppState>, settings: Settings) -> Result<(), String> {
    let old = cfg(&st);
    st.player.audio.eq.set(settings.eq);
    if old.discord_app_id != settings.discord_app_id {
        st.rpc.set_app_id(settings.discord_app_id.clone());
    }
    settings::save(&st.dir, &settings);
    if let Ok(mut s) = st.settings.lock() {
        *s = settings;
    }
    Ok(())
}

#[tauri::command]
pub async fn set_oauth_secret(st: State<'_, AppState>, secret: String) -> Result<(), String> {
    session::set_secret(secret.trim())?;
    st.api.set_oauth(cfg(&st).oauth_client_id, secret.trim().to_string()).await;
    Ok(())
}

#[tauri::command]
pub fn clear_cache(st: State<'_, AppState>) {
    stream::clear(&st.dir.join("audio"));
}

// ───────── вход в аккаунт ─────────

#[tauri::command]
pub async fn auth_status(st: State<'_, AppState>) -> Result<Value, String> {
    let s = st.api.session().await;
    Ok(json!({
        "logged_in": s.is_some(),
        "username": s.as_ref().map(|x| x.username.clone()),
        "avatar": s.as_ref().and_then(|x| x.avatar.clone()),
        "oauth_redirect": format!("http://127.0.0.1:{}/callback", cfg(&st).oauth_port),
    }))
}

async fn store_session(app: &AppHandle, st: &AppState, mut s: Session) -> Result<(), String> {
    st.api.set_session(Some(s.clone())).await;
    let me = match st.api.me().await {
        Ok(m) => m,
        Err(e) => {
            st.api.set_session(None).await;
            return Err(e);
        }
    };
    s.user_id = me["id"].as_u64().unwrap_or(0);
    s.username = me["username"].as_str().unwrap_or("").to_string();
    s.avatar = me["avatar_url"].as_str().map(String::from);
    st.api.set_session(Some(s.clone())).await;
    if let Err(e) = session::save(&s) {
        player::toast(app, &format!("{e}. Вход действует до закрытия приложения."));
    }
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_focus();
    }
    let _ = app.emit("auth-changed", ());
    Ok(())
}

/// Основной вход: окно с настоящей страницей входа SoundCloud; после входа забираем сессионный токен.
#[tauri::command]
pub async fn auth_web_login(app: AppHandle, st: State<'_, AppState>) -> Result<(), String> {
    if let Some(w) = app.get_webview_window("sc-login") {
        let _ = w.set_focus();
        return Ok(());
    }
    let url: tauri::Url = "https://soundcloud.com/signin".parse().map_err(|e| format!("{e}"))?;
    let site: tauri::Url = "https://soundcloud.com/".parse().map_err(|e| format!("{e}"))?;
    let win = WebviewWindowBuilder::new(&app, "sc-login", WebviewUrl::External(url))
        .title("Вход в SoundCloud")
        .inner_size(520.0, 780.0)
        .incognito(true)
        .build()
        .map_err(|e| e.to_string())?;
    let mut waited = 0u32;
    let token = loop {
        tokio::time::sleep(Duration::from_millis(1200)).await;
        waited += 1;
        if app.get_webview_window("sc-login").is_none() {
            return Err("Окно входа закрыто".into());
        }
        if waited > 500 {
            let _ = win.close();
            return Err("Время ожидания входа истекло".into());
        }
        if let Ok(cookies) = win.cookies_for_url(site.clone()) {
            if let Some(c) = cookies.iter().find(|c| c.name() == "oauth_token") {
                let v = c.value().to_string();
                if !v.is_empty() {
                    break v;
                }
            }
        }
    };
    let _ = win.close();
    store_session(&app, &st, Session { token, ..Default::default() }).await
}

/// Опционально: официальный OAuth 2.0 + PKCE через системный браузер (нужен свой client_id).
#[tauri::command]
pub async fn auth_oauth_login(app: AppHandle, st: State<'_, AppState>) -> Result<(), String> {
    let c = cfg(&st);
    if c.oauth_client_id.trim().is_empty() {
        return Err("Укажите client_id в настройках (раздел OAuth)".into());
    }
    let (pending, url) = oauth::begin(c.oauth_client_id.trim(), c.oauth_port);
    let state = pending.state.clone();
    *st.oauth.lock().await = Some(pending);
    let port = c.oauth_port;
    let code = tauri::async_runtime::spawn_blocking(move || oauth::listen(port, &url, &state))
        .await
        .map_err(|e| e.to_string())??;
    finish_oauth(&app, &st, &code).await
}

#[tauri::command]
pub async fn auth_oauth_code(app: AppHandle, st: State<'_, AppState>, code: String) -> Result<(), String> {
    finish_oauth(&app, &st, code.trim()).await
}

async fn finish_oauth(app: &AppHandle, st: &AppState, code: &str) -> Result<(), String> {
    let c = cfg(st);
    let secret = session::get_secret();
    let p = st.oauth.lock().await.take().ok_or("Сначала нажмите «Войти через OAuth»")?;
    let s = oauth::exchange(st.api.http(), c.oauth_client_id.trim(), &secret, &p, code).await?;
    st.api.set_oauth(c.oauth_client_id.trim().to_string(), secret).await;
    store_session(app, st, s).await
}

#[tauri::command]
pub async fn auth_logout(app: AppHandle, st: State<'_, AppState>) -> Result<(), String> {
    session::clear();
    st.api.set_session(None).await;
    let _ = app.emit("auth-changed", ());
    Ok(())
}

// ───────── каталог ─────────

#[tauri::command]
pub async fn search(st: State<'_, AppState>, query: String, offset: Option<u32>) -> Result<Page<Track>, String> {
    st.api.search(query.trim(), offset.unwrap_or(0)).await
}

#[tauri::command]
pub async fn home(st: State<'_, AppState>, kind: String, cursor: Option<String>) -> Result<Page<Track>, String> {
    match kind.as_str() {
        "feed" => st.api.feed(cursor).await,
        "history" => st.api.history().await,
        _ => st.api.charts().await,
    }
}

#[tauri::command]
pub async fn library_likes(st: State<'_, AppState>, cursor: Option<String>) -> Result<Page<Track>, String> {
    st.api.likes(cursor).await
}

#[tauri::command]
pub async fn library_playlists(st: State<'_, AppState>) -> Result<Vec<PlaylistLite>, String> {
    st.api.playlists().await
}

#[tauri::command]
pub async fn playlist_tracks(st: State<'_, AppState>, id: u64) -> Result<Vec<Track>, String> {
    st.api.playlist_tracks(id).await
}

#[tauri::command]
pub async fn liked_ids(st: State<'_, AppState>) -> Result<Vec<u64>, String> {
    if st.api.session().await.is_none() {
        return Ok(vec![]);
    }
    Ok(st.api.liked_ids().await)
}

#[tauri::command]
pub async fn toggle_like(st: State<'_, AppState>, track: Track, like: bool) -> Result<(), String> {
    st.api.set_like(track.id, like).await?;
    if like {
        st.wave.lock().await.feedback(&track, Fb::Like);
    }
    Ok(())
}

#[tauri::command]
pub async fn waveform(st: State<'_, AppState>, url: String) -> Result<Vec<u8>, String> {
    let u = url.replace(".png", ".json");
    if !u.starts_with("https://wave.sndcdn.com/") {
        return Err("Недопустимый адрес waveform".into());
    }
    let v: Value = st
        .api
        .http()
        .get(&u)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let samples: Vec<f64> = v["samples"].as_array().map(|a| a.iter().filter_map(|x| x.as_f64()).collect()).unwrap_or_default();
    if samples.is_empty() {
        return Err("Пустой waveform".into());
    }
    let h = v["height"].as_f64().unwrap_or(140.0).max(1.0);
    let n = 150usize;
    let out = (0..n)
        .map(|i| {
            let a = i * samples.len() / n;
            let b = (((i + 1) * samples.len() / n).max(a + 1)).min(samples.len());
            let avg = samples[a..b].iter().sum::<f64>() / (b - a) as f64;
            (avg / h * 255.0).clamp(0.0, 255.0) as u8
        })
        .collect();
    Ok(out)
}

// ───────── плеер ─────────

#[tauri::command]
pub async fn play_tracks(app: AppHandle, tracks: Vec<Track>, index: usize, wave: bool) -> Result<(), String> {
    player::play_list(&app, tracks, index, wave).await
}

#[tauri::command]
pub async fn play_index(app: AppHandle, index: usize) -> Result<(), String> {
    player::play_index(&app, index, true).await
}

#[tauri::command]
pub async fn toggle_play(app: AppHandle) {
    player::toggle(&app).await;
}

#[tauri::command]
pub async fn next_track(app: AppHandle, st: State<'_, AppState>) -> Result<(), String> {
    let (wave, cur) = {
        let q = st.player.q.lock().await;
        (q.wave, q.index.and_then(|i| q.tracks.get(i).cloned()))
    };
    if wave {
        if let Some(t) = cur {
            if st.player.audio.shared.pos_ms.load(std::sync::atomic::Ordering::Relaxed) < 20_000 {
                st.wave.lock().await.feedback(&t, Fb::Skip);
            }
        }
    }
    player::next(&app, true).await;
    Ok(())
}

#[tauri::command]
pub async fn prev_track(app: AppHandle) {
    player::prev(&app).await;
}

#[tauri::command]
pub async fn seek(app: AppHandle, ms: u64) {
    player::seek(&app, ms).await;
}

#[tauri::command]
pub fn set_volume(st: State<'_, AppState>, volume: f32, persist: bool) {
    let v = volume.clamp(0.0, 1.0);
    st.player.audio.send(crate::audio::Cmd::Volume(v));
    if persist {
        let snapshot = {
            let mut s = match st.settings.lock() {
                Ok(s) => s,
                Err(_) => return,
            };
            s.volume = v;
            s.clone()
        };
        settings::save(&st.dir, &snapshot);
    }
}

#[tauri::command]
pub fn set_eq(st: State<'_, AppState>, bands: [f32; 3], persist: bool) {
    st.player.audio.eq.set(bands);
    if persist {
        let snapshot = {
            let mut s = match st.settings.lock() {
                Ok(s) => s,
                Err(_) => return,
            };
            s.eq = bands;
            s.clone()
        };
        settings::save(&st.dir, &snapshot);
    }
}

#[tauri::command]
pub async fn set_shuffle(app: AppHandle, st: State<'_, AppState>, on: bool) -> Result<(), String> {
    {
        let mut q = st.player.q.lock().await;
        q.shuffle = on; // действует со следующего выбора трека; уже предзагруженный остаётся
    }
    player::emit_state(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn cycle_repeat(app: AppHandle, st: State<'_, AppState>) -> Result<(), String> {
    {
        let mut q = st.player.q.lock().await;
        q.repeat = (q.repeat + 1) % 3;
    }
    player::emit_state(&app).await;
    Ok(())
}

#[tauri::command]
pub async fn player_state(app: AppHandle) {
    player::emit_state(&app).await;
}

// ───────── «Моя волна» ─────────

#[tauri::command]
pub async fn wave_start(app: AppHandle, st: State<'_, AppState>) -> Result<(), String> {
    let batch = {
        let mut w = st.wave.lock().await;
        w.next_batch(&st.api, &[], 15).await
    };
    if batch.is_empty() {
        return Err("Не удалось подобрать треки. Проверьте подключение и вход в аккаунт.".into());
    }
    player::play_list(&app, batch, 0, true).await
}

#[tauri::command]
pub async fn wave_feedback(app: AppHandle, st: State<'_, AppState>, kind: String) -> Result<(), String> {
    let cur = {
        let q = st.player.q.lock().await;
        q.index.and_then(|i| q.tracks.get(i).cloned())
    };
    let Some(t) = cur else { return Ok(()) };
    match kind.as_str() {
        "like" => {
            if st.api.session().await.is_some() {
                st.api.set_like(t.id, true).await?;
            }
            st.wave.lock().await.feedback(&t, Fb::Like);
        }
        "dislike" => {
            st.wave.lock().await.feedback(&t, Fb::Dislike);
            player::next(&app, true).await;
        }
        _ => {}
    }
    Ok(())
}
