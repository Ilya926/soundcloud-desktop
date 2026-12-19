// Discord Rich Presence в отдельном потоке (IPC блокирующий). Если Discord не запущен — тихо ничего не делаем.
// TODO(discord): activity type «Listening» — доступен в discord-rich-presence ≥ 1.0 (сейчас «Playing»).
use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};
use std::{
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};

pub struct Info {
    pub title: String,
    pub artist: String,
    pub cover: Option<String>,
    pub url: Option<String>,
    pub start: i64,
    pub end: i64,
}

enum Msg {
    Set(Info),
    Clear,
    AppId(String),
}

pub struct Rpc {
    tx: Mutex<mpsc::Sender<Msg>>,
}

impl Rpc {
    pub fn set(&self, i: Info) {
        self.send(Msg::Set(i));
    }
    pub fn clear(&self) {
        self.send(Msg::Clear);
    }
    pub fn set_app_id(&self, id: String) {
        self.send(Msg::AppId(id));
    }
    fn send(&self, m: Msg) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(m);
        }
    }
}

pub fn spawn(app_id: String) -> Rpc {
    let (tx, rx) = mpsc::channel::<Msg>();
    std::thread::Builder::new()
        .name("discord-rpc".into())
        .spawn(move || run(app_id, rx))
        .expect("rpc thread");
    Rpc { tx: Mutex::new(tx) }
}

fn fit(s: &str, max: usize) -> String {
    let mut t: String = s.chars().take(max).collect();
    if t.chars().count() < 2 {
        t.push_str("  ");
    }
    t
}

fn run(mut app_id: String, rx: mpsc::Receiver<Msg>) {
    let mut client: Option<DiscordIpcClient> = None;
    let mut last_try: Option<Instant> = None;
    while let Ok(msg) = rx.recv() {
        match msg {
            Msg::AppId(id) => {
                if let Some(mut c) = client.take() {
                    let _ = c.close();
                }
                app_id = id;
                last_try = None;
            }
            Msg::Clear => {
                if let Some(c) = client.as_mut() {
                    if c.clear_activity().is_err() {
                        client = None;
                    }
                }
            }
            Msg::Set(info) => {
                if app_id.trim().is_empty() {
                    continue;
                }
                if client.is_none() && last_try.map_or(true, |t| t.elapsed() > Duration::from_secs(8)) {
                    last_try = Some(Instant::now());
                    if let Ok(mut c) = DiscordIpcClient::new(app_id.trim()) {
                        if c.connect().is_ok() {
                            client = Some(c);
                        }
                    }
                }
                let Some(c) = client.as_mut() else { continue };
                let details = fit(&info.title, 120);
                let state = fit(&info.artist, 120);
                let mut assets = activity::Assets::new().large_text(&details);
                if let Some(cv) = info.cover.as_deref() {
                    assets = assets.large_image(cv);
                }
                let mut act = activity::Activity::new()
                    .details(&details)
                    .state(&state)
                    .assets(assets)
                    .timestamps(activity::Timestamps::new().start(info.start).end(info.end));
                if let Some(u) = info.url.as_deref() {
                    act = act.buttons(vec![activity::Button::new("Слушать на SoundCloud", u)]);
                }
                if c.set_activity(act).is_err() {
                    client = None; // переподключимся при следующем обновлении
                }
            }
        }
    }
}
