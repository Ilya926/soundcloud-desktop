// Аудиопоток живёт в отдельном потоке (cpal-stream не Send). Позиция считается собственными часами,
// gapless — через предзагрузку следующего источника в очередь Sink.
use crate::eq::{Eq, EqParams};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use serde_json::json;
use std::{
    io::BufReader,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{self, RecvTimeoutError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc::UnboundedSender;

pub enum Cmd {
    Play { id: u64, path: PathBuf, start_ms: u64 },
    Preload { id: u64, path: PathBuf },
    Pause,
    Resume,
    Seek(u64),
    Volume(f32),
    Stop,
}

pub enum Evt {
    Ended(u64),
    Advanced(u64),
    PreloadLost,
    Skip(u64),
    Error(String),
}

#[derive(Default)]
pub struct Shared {
    pub pos_ms: AtomicU64,
    pub playing: AtomicBool,
    pub active: AtomicBool,
}

pub struct AudioHandle {
    tx: Mutex<mpsc::Sender<Cmd>>,
    pub shared: Arc<Shared>,
    pub eq: Arc<EqParams>,
}

impl AudioHandle {
    pub fn send(&self, c: Cmd) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(c);
        }
    }
}

pub fn spawn(app: AppHandle, evt: UnboundedSender<Evt>, volume: f32, eq: [f32; 3]) -> AudioHandle {
    let (tx, rx) = mpsc::channel::<Cmd>();
    let shared = Arc::new(Shared::default());
    let params = Arc::new(EqParams::default());
    params.set(eq);
    let (sh, pa) = (shared.clone(), params.clone());
    std::thread::Builder::new()
        .name("audio".into())
        .spawn(move || run(app, rx, evt, sh, pa, volume))
        .expect("audio thread");
    AudioHandle { tx: Mutex::new(tx), shared, eq: params }
}

#[derive(Default)]
struct Clock {
    base: u64,
    since: Option<Instant>,
}

impl Clock {
    fn pos(&self) -> u64 {
        self.base + self.since.map(|i| i.elapsed().as_millis() as u64).unwrap_or(0)
    }
    fn set(&mut self, ms: u64, running: bool) {
        self.base = ms;
        self.since = if running { Some(Instant::now()) } else { None };
    }
    fn pause(&mut self) {
        self.base = self.pos();
        self.since = None;
    }
    fn resume(&mut self) {
        if self.since.is_none() {
            self.since = Some(Instant::now());
        }
    }
}

fn decoder(path: &Path) -> Result<Decoder<BufReader<std::fs::File>>, String> {
    let f = std::fs::File::open(path).map_err(|e| format!("Файл кэша недоступен: {e}"))?;
    Decoder::new(BufReader::new(f)).map_err(|e| format!("Не удалось декодировать аудио: {e}"))
}

fn open(path: &Path, eq: &Arc<EqParams>) -> Result<impl Source<Item = f32> + Send, String> {
    Ok(Eq::new(decoder(path)?.convert_samples::<f32>(), eq.clone()))
}

fn open_skip(path: &Path, eq: &Arc<EqParams>, ms: u64) -> Result<impl Source<Item = f32> + Send, String> {
    Ok(Eq::new(
        decoder(path)?.convert_samples::<f32>().skip_duration(Duration::from_millis(ms)),
        eq.clone(),
    ))
}

fn run(
    app: AppHandle,
    rx: mpsc::Receiver<Cmd>,
    evt: UnboundedSender<Evt>,
    shared: Arc<Shared>,
    eq: Arc<EqParams>,
    volume: f32,
) {
    let mut out: Option<(OutputStream, OutputStreamHandle)> = None;
    let mut sink: Option<Sink> = None;
    let mut cur: Option<(u64, PathBuf)> = None;
    let mut next: Option<(u64, PathBuf)> = None;
    let mut clock = Clock::default();
    let mut vol = volume;
    let mut last_emit = Instant::now();

    loop {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(cmd) => match cmd {
                Cmd::Play { id, path, start_ms } => {
                    if out.is_none() {
                        match OutputStream::try_default() {
                            Ok(o) => out = Some(o),
                            Err(e) => {
                                let _ = evt.send(Evt::Error(format!("Нет устройства вывода звука: {e}")));
                                continue;
                            }
                        }
                    }
                    let handle = &out.as_ref().expect("stream").1;
                    let sk = match Sink::try_new(handle) {
                        Ok(s) => s,
                        Err(e) => {
                            let _ = evt.send(Evt::Error(format!("Не удалось открыть звуковое устройство: {e}")));
                            continue;
                        }
                    };
                    sk.set_volume(vol);
                    let res = if start_ms > 0 {
                        open_skip(&path, &eq, start_ms).map(|s| sk.append(s))
                    } else {
                        open(&path, &eq).map(|s| sk.append(s))
                    };
                    match res {
                        Ok(()) => {
                            if let Some(old) = sink.replace(sk) {
                                old.stop();
                            }
                            cur = Some((id, path));
                            next = None;
                            clock.set(start_ms, true);
                            shared.playing.store(true, Relaxed);
                            shared.active.store(true, Relaxed);
                        }
                        Err(e) => {
                            let _ = evt.send(Evt::Error(e));
                        }
                    }
                }
                Cmd::Preload { id, path } => {
                    if cur.is_some() && next.is_none() {
                        if let Some(s) = sink.as_ref() {
                            match open(&path, &eq) {
                                Ok(src) => {
                                    s.append(src);
                                    next = Some((id, path));
                                }
                                Err(e) => {
                                    let _ = evt.send(Evt::Error(e));
                                }
                            }
                        }
                    }
                }
                Cmd::Pause => {
                    if let Some(s) = &sink {
                        s.pause();
                        clock.pause();
                        shared.playing.store(false, Relaxed);
                    }
                }
                Cmd::Resume => {
                    if let (Some(s), Some(_)) = (&sink, &cur) {
                        s.play();
                        clock.resume();
                        shared.playing.store(true, Relaxed);
                    }
                }
                Cmd::Volume(v) => {
                    vol = v.clamp(0.0, 1.0);
                    if let Some(s) = &sink {
                        s.set_volume(vol);
                    }
                }
                Cmd::Seek(ms) => {
                    let paused = sink.as_ref().map(|s| s.is_paused()).unwrap_or(false);
                    let ok = sink
                        .as_ref()
                        .map(|s| s.try_seek(Duration::from_millis(ms)).is_ok())
                        .unwrap_or(false);
                    if ok {
                        clock.set(ms, !paused);
                    } else if let (Some((_, p)), Some(o)) = (cur.clone(), out.as_ref()) {
                        // Запасной путь: пересобрать источник с пропуском. Предзагруженный следующий теряется.
                        if let (Ok(ns), Ok(src)) = (Sink::try_new(&o.1), open_skip(&p, &eq, ms)) {
                            ns.set_volume(vol);
                            if paused {
                                ns.pause();
                            }
                            ns.append(src);
                            if let Some(old) = sink.replace(ns) {
                                old.stop();
                            }
                            clock.set(ms, !paused);
                            if next.take().is_some() {
                                let _ = evt.send(Evt::PreloadLost);
                            }
                        }
                    }
                }
                Cmd::Stop => {
                    if let Some(s) = sink.take() {
                        s.stop();
                    }
                    cur = None;
                    next = None;
                    clock.set(0, false);
                    shared.playing.store(false, Relaxed);
                    shared.active.store(false, Relaxed);
                }
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }

        if let Some(s) = sink.as_ref() {
            if next.is_some() && s.len() < 2 {
                let (id, p) = next.take().expect("next");
                cur = Some((id, p));
                clock.set(0, !s.is_paused());
                let _ = evt.send(Evt::Advanced(id));
            } else if s.empty() {
                if let Some((id, _)) = cur.take() {
                    clock.set(0, false);
                    shared.playing.store(false, Relaxed);
                    shared.active.store(false, Relaxed);
                    let _ = evt.send(Evt::Ended(id));
                }
            }
        }
        let pos = clock.pos();
        shared.pos_ms.store(pos, Relaxed);
        if shared.playing.load(Relaxed) && last_emit.elapsed() >= Duration::from_millis(250) {
            last_emit = Instant::now();
            let _ = app.emit("progress", json!({ "pos": pos }));
        }
    }
}
