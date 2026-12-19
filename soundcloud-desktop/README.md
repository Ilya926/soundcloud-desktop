# SoundCloud Desktop (неофициальный клиент)

Rust + Tauri 2, фронтенд на чистом HTML/CSS/JS без сборщика. Аудио: `rodio` + `symphonia`, 3-полосный эквалайзер, gapless через предзагрузку.

> Код не компилировался и не запускался в среде, где он писался: первая сборка может показать мелкие ошибки API.

## Запуск

1. Rust 1.77+ (`rustup`), на Linux: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev libasound2-dev libssl-dev libdbus-1-dev`. На Windows нужен WebView2 (есть в Windows 10/11).
2. Запуск: `cd src-tauri && cargo run --release`.
3. Установщик: `cargo install tauri-cli --version "^2"` и `cargo tauri icon src-tauri/icons/icon.png` (создаёт `.icns` для macOS), затем `cargo tauri build`.

## Вход

- Основной способ: кнопка «Войти через SoundCloud» открывает настоящую страницу входа в отдельном окне, после входа приложение забирает сессионный токен (как веб-плеер) и кладёт его в хранилище ОС. `client_id` для поиска и стриминга приложение получает с soundcloud.com само.
- Необязательно: OAuth 2.0 + PKCE через системный браузер (Настройки → OAuth). Нужен собственный `client_id`, redirect URI: `http://127.0.0.1:17653/callback`. Есть ручной ввод `code`.

## Discord

Создайте приложение на discord.com/developers, назовите его SoundCloud, вставьте Application ID в Настройки → Discord.

## Что есть

Вход, поиск, чарты, лента, история, лайки, плейлисты, «Моя волна» (related от лайков и прослушиваний + подписки, скоринг по жанрам, anti-repeat, состояние в `wave.json`), очередь, shuffle/repeat, seek по waveform, громкость, эквалайзер, дисковый кэш (LRU), Discord Rich Presence, трей, медиа-клавиши (Windows/Linux X11), уведомления, горячие клавиши (пробел, ←/→, Ctrl+←/→, ↑/↓, M, L).

## Известные ограничения (TODO в коде)

- Декодируется только mp3 (128 кбит/с). Go+ AAC 256 — fMP4-HLS, нужен ffmpeg-сайдкар (`TODO(premium)` в `api.rs`).
- Трек сначала целиком скачивается в кэш и только потом играет (`TODO(stream)` в `stream.rs`).
- Discord показывает статус «Playing», а не «Listening» (`TODO(discord)`).
- Глобальные медиа-клавиши на macOS (`TODO(macos)`), custom URL scheme для OAuth (`TODO(oauth)`).
- Метаданные не кэшируются в `sled`/`redb`, только аудио на диске.
- Эндпоинты api-v2 неофициальные и могут измениться.
