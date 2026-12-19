// OAuth 2.0 Authorization Code + PKCE (S256) с loopback-сервером.
// Нужен собственный client_id (зарегистрированное приложение SoundCloud) —
// основной путь входа без client_id реализован через окно SoundCloud (см. commands::auth_web_login).
// TODO(oauth): custom URL scheme `soundcloud-desktop://callback` как запасной redirect.
use crate::session::{now, Session};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

const AUTH_URL: &str = "https://secure.soundcloud.com/authorize";
const TOKEN_URL: &str = "https://secure.soundcloud.com/oauth/token";

pub struct Pending {
    pub verifier: String,
    pub redirect: String,
    pub state: String,
}

fn rnd(n: usize) -> String {
    let mut b = vec![0u8; n];
    rand::thread_rng().fill_bytes(&mut b);
    B64.encode(b)
}

pub fn begin(client_id: &str, port: u16) -> (Pending, String) {
    let verifier = rnd(64);
    let challenge = B64.encode(Sha256::digest(verifier.as_bytes()));
    let state = rnd(24);
    let redirect = format!("http://127.0.0.1:{port}/callback");
    let mut u = reqwest::Url::parse(AUTH_URL).expect("static url");
    u.query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &redirect)
        .append_pair("response_type", "code")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state);
    (Pending { verifier, redirect, state }, u.to_string())
}

fn page(msg: &str) -> tiny_http::Response<std::io::Cursor<Vec<u8>>> {
    let html = format!(
        "<!doctype html><meta charset=utf-8><title>SoundCloud</title>\
         <body style=\"font-family:sans-serif;background:#121212;color:#eee;display:grid;place-items:center;height:100vh;margin:0\">\
         <div style=\"text-align:center\"><h2 style=\"color:#ff5500\">{msg}</h2></div>"
    );
    let mut r = tiny_http::Response::from_string(html);
    if let Ok(h) = tiny_http::Header::from_bytes("Content-Type", "text/html; charset=utf-8") {
        r = r.with_header(h);
    }
    r
}

/// Блокирующий вызов: поднимает сервер, открывает браузер, ждёт `code`.
pub fn listen(port: u16, auth_url: &str, state: &str) -> Result<String, String> {
    let server = tiny_http::Server::http(("127.0.0.1", port))
        .map_err(|e| format!("Порт {port} занят или недоступен: {e}"))?;
    open::that(auth_url).map_err(|e| format!("Не удалось открыть браузер: {e}"))?;
    let deadline = Instant::now() + Duration::from_secs(240);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("Время ожидания входа истекло".into());
        }
        let req = match server.recv_timeout(left.min(Duration::from_secs(1))) {
            Ok(Some(r)) => r,
            Ok(None) => continue,
            Err(e) => return Err(e.to_string()),
        };
        let url = match reqwest::Url::parse(&format!("http://127.0.0.1{}", req.url())) {
            Ok(u) => u,
            Err(_) => {
                let _ = req.respond(tiny_http::Response::empty(400));
                continue;
            }
        };
        if url.path() != "/callback" {
            let _ = req.respond(tiny_http::Response::empty(404));
            continue;
        }
        let q: HashMap<String, String> = url.query_pairs().into_owned().collect();
        if let Some(err) = q.get("error") {
            let _ = req.respond(page("Вход отклонён. Можно закрыть вкладку."));
            return Err(format!("SoundCloud отклонил вход: {err}"));
        }
        if q.get("state").map(String::as_str) != Some(state) {
            let _ = req.respond(page("Неверный state. Попробуйте ещё раз."));
            return Err("Проверка state не пройдена".into());
        }
        let Some(code) = q.get("code").cloned() else {
            let _ = req.respond(page("Нет кода авторизации."));
            return Err("В ответе нет code".into());
        };
        let _ = req.respond(page("Готово! Можно закрыть вкладку и вернуться в приложение."));
        return Ok(code);
    }
}

#[derive(Deserialize)]
struct Tok {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
}

async fn post_token(http: &reqwest::Client, form: &[(&str, &str)]) -> Result<Tok, String> {
    let r = http.post(TOKEN_URL).form(form).send().await.map_err(|e| format!("Сеть: {e}"))?;
    if !r.status().is_success() {
        return Err(format!("Обмен токена не удался: HTTP {}", r.status().as_u16()));
    }
    r.json::<Tok>().await.map_err(|e| format!("Некорректный ответ токена: {e}"))
}

fn to_session(t: Tok, old_refresh: Option<&str>) -> Session {
    Session {
        token: t.access_token,
        refresh_token: t.refresh_token.or_else(|| old_refresh.map(String::from)),
        expires_at: now() + t.expires_in.unwrap_or(3600),
        ..Default::default()
    }
}

pub async fn exchange(
    http: &reqwest::Client,
    client_id: &str,
    secret: &str,
    p: &Pending,
    code: &str,
) -> Result<Session, String> {
    let mut form = vec![
        ("grant_type", "authorization_code"),
        ("client_id", client_id),
        ("redirect_uri", p.redirect.as_str()),
        ("code_verifier", p.verifier.as_str()),
        ("code", code),
    ];
    if !secret.is_empty() {
        form.push(("client_secret", secret));
    }
    Ok(to_session(post_token(http, &form).await?, None))
}

pub async fn refresh(
    http: &reqwest::Client,
    client_id: &str,
    secret: &str,
    refresh_token: &str,
) -> Result<Session, String> {
    let mut form = vec![
        ("grant_type", "refresh_token"),
        ("client_id", client_id),
        ("refresh_token", refresh_token),
    ];
    if !secret.is_empty() {
        form.push(("client_secret", secret));
    }
    Ok(to_session(post_token(http, &form).await?, Some(refresh_token)))
}
