use crate::api::{Api, Track};
use reqwest::Url;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::SystemTime,
};

pub fn cached(dir: &Path, id: u64) -> Option<PathBuf> {
    let p = dir.join(format!("{id}.mp3"));
    if p.is_file() {
        // «касание» для LRU
        if let Ok(f) = fs::OpenOptions::new().write(true).open(&p) {
            let _ = f.set_modified(SystemTime::now());
        }
        Some(p)
    } else {
        None
    }
}

/// Скачивает трек целиком в дисковый кэш (RAM почти не используется). Возвращает (путь, это_фрагмент).
// TODO(stream): играть во время загрузки (сейчас старт после полной загрузки — ~1–2 с для обычного трека).
pub async fn download(api: &Api, t: &Track, dir: &Path, limit_mb: u64) -> Result<(PathBuf, bool), String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if t.policy.as_deref() == Some("BLOCK") {
        return Err("Трек недоступен в вашем регионе".into());
    }
    let s = api.stream(t).await?;
    let name = if s.snipped { format!("{}.snip.mp3", t.id) } else { format!("{}.mp3", t.id) };
    let target = dir.join(&name);
    let part = dir.join(format!("{name}.part"));
    let res = if s.hls { fetch_hls(api, &s.url, &part).await } else { fetch_plain(api, &s.url, &part).await };
    if let Err(e) = res {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    fs::rename(&part, &target).map_err(|e| e.to_string())?;
    prune(dir, limit_mb, &target);
    Ok((target, s.snipped))
}

async fn append_url(api: &Api, url: &str, f: &mut fs::File) -> Result<(), String> {
    let mut r = api.http().get(url).send().await.map_err(|e| format!("Сеть: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("Сервер аудио вернул HTTP {}", r.status().as_u16()));
    }
    while let Some(chunk) = r.chunk().await.map_err(|e| format!("Сеть: {e}"))? {
        f.write_all(&chunk).map_err(|e| format!("Диск: {e}"))?;
    }
    Ok(())
}

async fn fetch_plain(api: &Api, url: &str, part: &Path) -> Result<(), String> {
    let mut f = fs::File::create(part).map_err(|e| e.to_string())?;
    append_url(api, url, &mut f).await
}

async fn fetch_hls(api: &Api, url: &str, part: &Path) -> Result<(), String> {
    let mut pl_url = Url::parse(url).map_err(|e| e.to_string())?;
    let mut text = String::new();
    for _ in 0..2 {
        text = api
            .http()
            .get(pl_url.clone())
            .send()
            .await
            .map_err(|e| format!("Сеть: {e}"))?
            .text()
            .await
            .map_err(|e| format!("Сеть: {e}"))?;
        // master-плейлист → берём первый вариант
        if text.contains("#EXT-X-STREAM-INF") {
            let variant = text.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'));
            match variant {
                Some(v) => pl_url = pl_url.join(v).map_err(|e| e.to_string())?,
                None => return Err("Пустой HLS-плейлист".into()),
            }
        } else {
            break;
        }
    }
    if text.contains("#EXT-X-MAP") {
        return Err("fMP4-HLS (AAC) не поддерживается декодером".into());
    }
    let segs: Vec<Url> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| pl_url.join(l).ok())
        .collect();
    if segs.is_empty() {
        return Err("HLS-плейлист без сегментов".into());
    }
    let mut f = fs::File::create(part).map_err(|e| e.to_string())?;
    for s in segs {
        append_url(api, s.as_str(), &mut f).await?;
    }
    Ok(())
}

fn prune(dir: &Path, limit_mb: u64, keep: &Path) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut files: Vec<(SystemTime, u64, PathBuf)> = rd
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            if !m.is_file() {
                return None;
            }
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort_by_key(|f| f.0);
    for (_, len, p) in files {
        if total <= limit_mb * 1_048_576 {
            break;
        }
        if p == keep {
            continue;
        }
        if fs::remove_file(&p).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

pub fn clear(dir: &Path) {
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let _ = fs::remove_file(e.path());
        }
    }
}
