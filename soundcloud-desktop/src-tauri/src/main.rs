#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod api;
mod audio;
mod commands;
mod discord;
mod eq;
mod oauth;
mod player;
mod session;
mod settings;
mod stream;
mod wave;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, WindowEvent,
};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Shortcut, ShortcutState};
use tokio::sync::Mutex as AsyncMutex;

pub struct AppState {
    pub dir: PathBuf,
    pub settings: Mutex<settings::Settings>,
    pub api: Arc<api::Api>,
    pub player: player::Player,
    pub wave: AsyncMutex<wave::Wave>,
    pub rpc: discord::Rpc,
    pub oauth: AsyncMutex<Option<oauth::Pending>>,
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let toggle = MenuItem::with_id(app, "toggle", "Пауза / воспроизведение", true, None::<&str>)?;
    let prev = MenuItem::with_id(app, "prev", "Предыдущий трек", true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", "Следующий трек", true, None::<&str>)?;
    let show = MenuItem::with_id(app, "show", "Показать окно", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&toggle, &prev, &next, &show, &quit])?;
    TrayIconBuilder::new()
        .icon(app.default_window_icon().expect("window icon").clone())
        .tooltip("SoundCloud")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| {
            let a = app.clone();
            match event.id.as_ref() {
                "toggle" => {
                    tauri::async_runtime::spawn(async move { player::toggle(&a).await });
                }
                "prev" => {
                    tauri::async_runtime::spawn(async move { player::prev(&a).await });
                }
                "next" => {
                    tauri::async_runtime::spawn(async move { player::next(&a, true).await });
                }
                "show" => show_main(&a),
                "quit" => a.exit(0),
                _ => {}
            }
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

fn main() {
    tracing_subscriber::fmt().with_max_level(tracing::Level::INFO).init();

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let a = app.clone();
                    match shortcut.key {
                        Code::MediaPlayPause => {
                            tauri::async_runtime::spawn(async move { player::toggle(&a).await });
                        }
                        Code::MediaTrackNext => {
                            tauri::async_runtime::spawn(async move { player::next(&a, true).await });
                        }
                        Code::MediaTrackPrevious => {
                            tauri::async_runtime::spawn(async move { player::prev(&a).await });
                        }
                        _ => {}
                    }
                })
                .build(),
        )
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            std::fs::create_dir_all(&dir)?;
            let cfg = settings::load(&dir);
            let api = Arc::new(api::Api::new(dir.clone()));

            let (evt_tx, mut evt_rx) = tokio::sync::mpsc::unbounded_channel::<audio::Evt>();
            let audio = audio::spawn(app.handle().clone(), evt_tx.clone(), cfg.volume, cfg.eq);
            let rpc = discord::spawn(cfg.discord_app_id.clone());

            app.manage(AppState {
                dir: dir.clone(),
                settings: Mutex::new(cfg.clone()),
                api: api.clone(),
                player: player::Player::new(audio, evt_tx),
                wave: AsyncMutex::new(wave::Wave::load(&dir)),
                rpc,
                oauth: AsyncMutex::new(None),
            });

            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                while let Some(e) = evt_rx.recv().await {
                    player::on_event(&handle, e).await;
                }
            });

            // Восстановление сессии из хранилища ОС
            let (id, secret) = (cfg.oauth_client_id.clone(), session::get_secret());
            let saved = session::load();
            tauri::async_runtime::block_on(async {
                api.set_oauth(id, secret).await;
                if let Some(s) = saved {
                    api.set_session(Some(s)).await;
                }
            });

            build_tray(app)?;

            // Медиа-клавиши. TODO(macos): глобальные media-keys на macOS требуют MPRemoteCommandCenter (крейт souvlaki).
            let gs = app.global_shortcut();
            for code in [Code::MediaPlayPause, Code::MediaTrackNext, Code::MediaTrackPrevious] {
                let _ = gs.register(Shortcut::new(None, code));
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    let hide = window
                        .state::<AppState>()
                        .settings
                        .lock()
                        .map(|s| s.close_to_tray)
                        .unwrap_or(false);
                    if hide {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::set_oauth_secret,
            commands::clear_cache,
            commands::auth_status,
            commands::auth_web_login,
            commands::auth_oauth_login,
            commands::auth_oauth_code,
            commands::auth_logout,
            commands::search,
            commands::home,
            commands::library_likes,
            commands::library_playlists,
            commands::playlist_tracks,
            commands::liked_ids,
            commands::toggle_like,
            commands::waveform,
            commands::play_tracks,
            commands::play_index,
            commands::toggle_play,
            commands::next_track,
            commands::prev_track,
            commands::seek,
            commands::set_volume,
            commands::set_eq,
            commands::set_shuffle,
            commands::cycle_repeat,
            commands::player_state,
            commands::wave_start,
            commands::wave_feedback,
        ])
        .run(tauri::generate_context!())
        .expect("ошибка запуска приложения");
}
