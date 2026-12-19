use crate::{
    api::Track,
    audio::{AudioHandle, Cmd, Evt},
    discord, stream, AppState,
};
use rand::seq::SliceRandom;
use serde_json::json;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering::SeqCst},
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::{mpsc::UnboundedSender, Mutex};

#[derive(Default)]
pub struct Queue {
    pub tracks: Vec<Track>,
    pub index: Option<usize>,
    pub shuffle: bool,
    pub repeat: u8, // 0 — выкл, 1 — всё, 2 — один трек
    pub preloaded: Option<usize>,
    pub history: Vec<usize>,
    pub wave: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub fails: u8,
    pub recent: Vec<u64>,
}

pub struct Player {
    pub audio: AudioHandle,
    pub q: Mutex<Queue>,
    pub gen: AtomicU64,
    pub evt: UnboundedSender<Evt>,
}

impl Player {
    pub fn new(audio: AudioHandle, evt: UnboundedSender<Evt>) -> Self {
        Self { audio, q: Mutex::new(Queue::default()), gen: AtomicU64::new(0), evt }
    }
}

pub fn toast(app: &AppHandle, msg: &str) {
    let _ = app.emit("toast", msg);
}

pub async fn emit_state(app: &AppHandle) {
    let st = app.state::<AppState>();
    let playing = st.player.audio.shared.playing.load(SeqCst);
    let q = st.player.q.lock().await;
    let _ = app.emit(
        "player-state",
        json!({
            "queue": q.tracks,
            "index": q.index,
            "playing": playing,
            "shuffle": q.shuffle,
            "repeat": q.repeat,
            "loading": q.loading,
            "error": q.error,
            "wave": q.wave,
        }),
    );
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn big_cover(t: &Track) -> Option<String> {
    t.artwork_url
        .clone()
        .or_else(|| t.user.as_ref().and_then(|u| u.avatar_url.clone()))
        .map(|u| u.replace("-large.", "-t500x500."))
}

fn update_rpc(app: &AppHandle, t: &Track, pos_ms: u64) {
    let st = app.state::<AppState>();
    let start = now_secs() - (pos_ms / 1000) as i64;
    st.rpc.set(discord::Info {
        title: t.title.clone(),
        artist: t.artist(),
        cover: big_cover(t),
        url: t.permalink_url.clone(),
        start,
        end: start + (t.duration / 1000) as i64,
    });
}

async fn current(app: &AppHandle) -> Option<Track> {
    let st = app.state::<AppState>();
    let q = st.player.q.lock().await;
    q.index.and_then(|i| q.tracks.get(i).cloned())
}

pub async fn play_list(app: &AppHandle, tracks: Vec<Track>, index: usize, wave: bool) -> Result<(), String> {
    let st = app.state::<AppState>();
    {
        let mut q = st.player.q.lock().await;
        q.tracks = tracks;
        q.history.clear();
        q.recent.clear();
        q.wave = wave;
        q.fails = 0;
    }
    play_index(app, index, false).await
}

async fn prepare(app: &AppHandle, t: &Track) -> Result<(PathBuf, bool), String> {
    let st = app.state::<AppState>();
    let dir = st.dir.join("audio");
    if let Some(p) = stream::cached(&dir, t.id) {
        return Ok((p, false));
    }
    let limit = st.settings.lock().map(|s| s.cache_mb).unwrap_or(500);
    let full = st.api.track(t.id).await?;
    stream::download(&st.api, &full, &dir, limit).await
}

pub async fn play_index(app: &AppHandle, idx: usize, push: bool) -> Result<(), String> {
    let st = app.state::<AppState>();
    let pl = &st.player;
    let gen = pl.gen.fetch_add(1, SeqCst) + 1;
    let track = {
        let mut q = pl.q.lock().await;
        let t = q.tracks.get(idx).cloned().ok_or("Трек не найден в очереди")?;
        if push {
            if let Some(c) = q.index {
                q.history.push(c);
                if q.history.len() > 100 {
                    q.history.remove(0);
                }
            }
        }
        q.index = Some(idx);
        q.preloaded = None;
        q.loading = true;
        q.error = None;
        t
    };
    pl.audio.send(Cmd::Stop);
    st.rpc.clear();
    emit_state(app).await;

    match prepare(app, &track).await {
        Ok((path, snipped)) => {
            if pl.gen.load(SeqCst) != gen {
                return Ok(());
            }
            pl.audio.send(Cmd::Play { id: track.id, path, start_ms: 0 });
            {
                let mut q = pl.q.lock().await;
                q.loading = false;
                q.fails = 0;
                q.recent.push(track.id);
                if q.recent.len() > 50 {
                    q.recent.remove(0);
                }
            }
            emit_state(app).await;
            if snipped {
                toast(app, "Доступен только 30-секундный фрагмент (для полной версии нужна подписка Go+)");
            }
            on_track_started(app, &track);
            let a = app.clone();
            tauri::async_runtime::spawn(async move { preload(&a, gen).await });
            Ok(())
        }
        Err(e) => {
            if pl.gen.load(SeqCst) != gen {
                return Ok(());
            }
            let skip = {
                let mut q = pl.q.lock().await;
                q.loading = false;
                q.error = Some(e.clone());
                q.fails += 1;
                q.fails < 3 && q.tracks.len() > 1
            };
            emit_state(app).await;
            toast(app, &e);
            if skip {
                let tx = pl.evt.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(1200)).await;
                    let _ = tx.send(Evt::Skip(gen));
                });
            }
            Err(e)
        }
    }
}

fn on_track_started(app: &AppHandle, t: &Track) {
    update_rpc(app, t, 0);
    let st = app.state::<AppState>();
    let notify = st.settings.lock().map(|s| s.notifications).unwrap_or(false);
    if notify {
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder().title(t.title.clone()).body(t.artist()).show();
    }
}

fn pick_next(q: &mut Queue, manual: bool) -> Option<usize> {
    let cur = q.index?;
    let len = q.tracks.len();
    if len == 0 {
        return None;
    }
    if q.repeat == 2 && !manual {
        return None;
    }
    if q.shuffle {
        if len == 1 {
            return if q.repeat > 0 || manual { Some(0) } else { None };
        }
        let avoid: Vec<usize> =
            q.history.iter().rev().take((len / 2).min(20)).copied().chain([cur]).collect();
        let mut pool: Vec<usize> = (0..len).filter(|i| !avoid.contains(i)).collect();
        if pool.is_empty() {
            pool = (0..len).filter(|i| *i != cur).collect();
        }
        return pool.choose(&mut rand::thread_rng()).copied();
    }
    if cur + 1 < len {
        Some(cur + 1)
    } else if q.repeat > 0 {
        Some(0)
    } else {
        None
    }
}

async fn extend_wave(app: &AppHandle) {
    let st = app.state::<AppState>();
    let recent: Vec<u64> = {
        let q = st.player.q.lock().await;
        q.recent.iter().rev().take(5).rev().copied().collect()
    };
    let batch = {
        let mut w = st.wave.lock().await;
        w.next_batch(&st.api, &recent, 12).await
    };
    if batch.is_empty() {
        return;
    }
    {
        let mut q = st.player.q.lock().await;
        if let Some(i) = q.index {
            if i > 40 {
                let cut = i - 10;
                q.tracks.drain(..cut);
                q.index = Some(i - cut);
                q.history.clear();
                q.preloaded = None;
            }
        }
        q.tracks.extend(batch);
    }
    emit_state(app).await;
}

async fn preload(app: &AppHandle, gen: u64) {
    let st = app.state::<AppState>();
    let pl = &st.player;
    let need_more = {
        let q = pl.q.lock().await;
        q.wave && q.index.map_or(false, |i| i + 3 >= q.tracks.len())
    };
    if need_more {
        extend_wave(app).await;
    }
    if pl.gen.load(SeqCst) != gen {
        return;
    }
    let (n, t) = {
        let mut q = pl.q.lock().await;
        match pick_next(&mut q, false) {
            Some(n) => (n, q.tracks[n].clone()),
            None => return,
        }
    };
    let Ok((path, snipped)) = prepare(app, &t).await else { return };
    if snipped || pl.gen.load(SeqCst) != gen {
        return;
    }
    pl.audio.send(Cmd::Preload { id: t.id, path });
    pl.q.lock().await.preloaded = Some(n);
}

pub async fn next(app: &AppHandle, manual: bool) {
    let st = app.state::<AppState>();
    let pl = &st.player;
    let (repeat_one, cur) = {
        let q = pl.q.lock().await;
        (q.repeat == 2 && !manual, q.index)
    };
    if repeat_one {
        if let Some(i) = cur {
            let _ = play_index(app, i, false).await;
        }
        return;
    }
    let mut n = {
        let mut q = pl.q.lock().await;
        q.preloaded.or_else(|| pick_next(&mut q, manual))
    };
    if n.is_none() && pl.q.lock().await.wave {
        extend_wave(app).await;
        let mut q = pl.q.lock().await;
        n = pick_next(&mut q, manual);
    }
    match n {
        Some(i) => {
            let _ = play_index(app, i, true).await;
        }
        None if !manual => {
            st.rpc.clear();
            emit_state(app).await;
        }
        None => {}
    }
}

pub async fn prev(app: &AppHandle) {
    let st = app.state::<AppState>();
    let pl = &st.player;
    if pl.audio.shared.pos_ms.load(SeqCst) > 3000 {
        seek(app, 0).await;
        return;
    }
    let target = {
        let mut q = pl.q.lock().await;
        q.history.pop().or_else(|| q.index.and_then(|i| i.checked_sub(1)))
    };
    match target {
        Some(i) => {
            let _ = play_index(app, i, false).await;
        }
        None => seek(app, 0).await,
    }
}

pub async fn seek(app: &AppHandle, ms: u64) {
    let st = app.state::<AppState>();
    st.player.audio.send(Cmd::Seek(ms));
    st.player.audio.shared.pos_ms.store(ms, SeqCst);
    if st.player.audio.shared.playing.load(SeqCst) {
        if let Some(t) = current(app).await {
            update_rpc(app, &t, ms);
        }
    }
}

pub async fn toggle(app: &AppHandle) {
    let st = app.state::<AppState>();
    let pl = &st.player;
    let sh = &pl.audio.shared;
    if !sh.active.load(SeqCst) {
        let idx = pl.q.lock().await.index;
        if let Some(i) = idx {
            let _ = play_index(app, i, false).await;
        }
        return;
    }
    if sh.playing.load(SeqCst) {
        sh.playing.store(false, SeqCst);
        pl.audio.send(Cmd::Pause);
        st.rpc.clear();
    } else {
        sh.playing.store(true, SeqCst);
        pl.audio.send(Cmd::Resume);
        if let Some(t) = current(app).await {
            update_rpc(app, &t, sh.pos_ms.load(SeqCst));
        }
    }
    emit_state(app).await;
}

pub async fn on_event(app: &AppHandle, e: Evt) {
    let st = app.state::<AppState>();
    let pl = &st.player;
    match e {
        Evt::Ended(id) => {
            if current(app).await.map_or(false, |t| t.id == id) {
                next(app, false).await;
            }
        }
        Evt::Advanced(_) => {
            let t = {
                let mut q = pl.q.lock().await;
                match q.preloaded.take() {
                    Some(p) => {
                        if let Some(c) = q.index {
                            q.history.push(c);
                        }
                        q.index = Some(p);
                        q.loading = false;
                        let t = q.tracks.get(p).cloned();
                        if let Some(t) = &t {
                            q.recent.push(t.id);
                        }
                        t
                    }
                    None => None,
                }
            };
            if let Some(t) = t {
                let gen = pl.gen.fetch_add(1, SeqCst) + 1;
                emit_state(app).await;
                on_track_started(app, &t);
                let a = app.clone();
                tauri::async_runtime::spawn(async move { preload(&a, gen).await });
            }
        }
        Evt::PreloadLost => {
            pl.q.lock().await.preloaded = None;
            let gen = pl.gen.load(SeqCst);
            let a = app.clone();
            tauri::async_runtime::spawn(async move { preload(&a, gen).await });
        }
        Evt::Skip(g) => {
            if pl.gen.load(SeqCst) == g {
                next(app, true).await;
            }
        }
        Evt::Error(m) => toast(app, &m),
    }
}
