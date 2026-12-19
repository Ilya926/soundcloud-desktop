'use strict';
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

const ICONS = {
  play: 'M8 5v14l11-7z',
  pause: 'M6 5h4v14H6zm8 0h4v14h-4z',
  prev: 'M6 6h2v12H6zm3.5 6 8.5 6V6z',
  next: 'M16 6h2v12h-2zM6 18l8.5-6L6 6z',
  shuffle: 'M10.59 9.17 5.41 4 4 5.41l5.17 5.17 1.42-1.41zM14.5 4l2.04 2.04L4 18.59 5.41 20 17.96 7.46 20 9.5V4h-5.5zm.33 9.41-1.41 1.41 3.13 3.13L14.5 20H20v-5.5l-2.04 2.04-3.13-3.13z',
  repeat: 'M7 7h10v3l4-4-4-4v3H5v6h2V7zm10 10H7v-3l-4 4 4 4v-3h12v-6h-2v4z',
  heart: 'M16.5 3c-1.74 0-3.41.81-4.5 2.09C10.91 3.81 9.24 3 7.5 3 4.42 3 2 5.42 2 8.5c0 3.78 3.4 6.86 8.55 11.54L12 21.35l1.45-1.32C18.6 15.36 22 12.28 22 8.5 22 5.42 19.58 3 16.5 3zm-4.4 15.55-.1.1-.1-.1C7.14 14.24 4 11.39 4 8.5 4 6.5 5.5 5 7.5 5c1.54 0 3.04.99 3.57 2.36h1.87C13.46 5.99 14.96 5 16.5 5c2 0 3.5 1.5 3.5 3.5 0 2.89-3.14 5.74-7.9 10.05z',
  heartOn: 'M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z',
  queue: 'M3 13h2v-2H3v2zm0 4h2v-2H3v2zm0-8h2V7H3v2zm4 4h14v-2H7v2zm0 4h14v-2H7v2zM7 7v2h14V7H7z',
  vol: 'M3 9v6h4l5 5V4L7 9H3zm13.5 3c0-1.77-1.02-3.29-2.5-4.03v8.05c1.48-.73 2.5-2.25 2.5-4.02z',
  mute: 'M16.5 12c0-1.77-1.02-3.29-2.5-4.03v2.21l2.45 2.45c.03-.2.05-.41.05-.63zm2.5 0c0 .94-.2 1.82-.54 2.64l1.51 1.51C20.63 14.91 21 13.5 21 12c0-4.28-2.99-7.86-7-8.77v2.06c2.89.86 5 3.54 5 6.71zM4.27 3 3 4.27 7.73 9H3v6h4l5 5v-6.73l4.25 4.25c-.67.52-1.42.93-2.25 1.18v2.06c1.38-.31 2.63-.95 3.69-1.81L19.73 21 21 19.73l-9-9L4.27 3zM12 4 9.91 6.09 12 8.18V4z',
  search: 'M15.5 14h-.79l-.28-.27A6.471 6.471 0 0 0 16 9.5 6.5 6.5 0 1 0 9.5 16c1.61 0 3.09-.59 4.23-1.57l.27.28v.79l5 4.99L20.49 19l-4.99-5zm-6 0C7.01 14 5 11.99 5 9.5S7.01 5 9.5 5 14 7.01 14 9.5 11.99 14 9.5 14z',
  home: 'M10 20v-6h4v6h5v-8h3L12 3 2 12h3v8z',
  wave: 'M4 10h2v4H4zm4-4h2v12H8zm4-3h2v18h-2zm4 3h2v12h-2zm4 4h2v4h-2z',
  library: 'M4 6H2v14c0 1.1.9 2 2 2h14v-2H4V6zm16-4H8c-1.1 0-2 .9-2 2v12c0 1.1.9 2 2 2h12c1.1 0 2-.9 2-2V4c0-1.1-.9-2-2-2zm0 14H8V4h12v12z',
  gear: 'M19.14 12.94c.04-.3.06-.61.06-.94 0-.32-.02-.64-.07-.94l2.03-1.58a.49.49 0 0 0 .12-.61l-1.92-3.32a.488.488 0 0 0-.59-.22l-2.39.96c-.5-.38-1.03-.7-1.62-.94l-.36-2.54a.484.484 0 0 0-.48-.41h-3.84c-.24 0-.43.17-.47.41l-.36 2.54c-.59.24-1.13.57-1.62.94l-2.39-.96c-.22-.08-.47 0-.59.22L2.74 8.87c-.12.21-.08.47.12.61l2.03 1.58c-.05.3-.09.63-.09.94s.02.64.07.94l-2.03 1.58a.49.49 0 0 0-.12.61l1.92 3.32c.12.22.37.29.59.22l2.39-.96c.5.38 1.03.7 1.62.94l.36 2.54c.05.24.24.41.48.41h3.84c.24 0 .44-.17.47-.41l.36-2.54c.59-.24 1.13-.56 1.62-.94l2.39.96c.22.08.47 0 .59-.22l1.92-3.32c.12-.22.07-.47-.12-.61l-2.01-1.58zM12 15.6c-1.98 0-3.6-1.62-3.6-3.6s1.62-3.6 3.6-3.6 3.6 1.62 3.6 3.6-1.62 3.6-3.6 3.6z',
  up: 'M1 21h4V9H1v12zm22-11c0-1.1-.9-2-2-2h-6.31l.95-4.57.03-.32c0-.41-.17-.79-.44-1.06L14.17 1 7.59 7.59C7.22 7.95 7 8.45 7 9v10c0 1.1.9 2 2 2h9c.83 0 1.54-.5 1.84-1.22l3.02-7.05c.09-.23.14-.47.14-.73v-2z',
  down: 'M15 3H6c-.83 0-1.54.5-1.84 1.22l-3.02 7.05c-.09.23-.14.47-.14.73v2c0 1.1.9 2 2 2h6.31l-.95 4.57-.03.32c0 .41.17.79.44 1.06L9.83 23l6.59-6.59c.36-.36.58-.86.58-1.41V5c0-1.1-.9-2-2-2zm4 0v12h4V3h-4z',
};
const icon = n => `<svg viewBox="0 0 24 24" aria-hidden="true" fill="currentColor"><path d="${ICONS[n]}"/></svg>`;

const S = {
  auth: { logged_in: false },
  settings: null,
  p: { queue: [], index: null, playing: false, shuffle: false, repeat: 0, loading: false, wave: false },
  pos: 0,
  liked: new Set(),
  view: 'home',
  homeTab: 'charts',
  libTab: 'likes',
  list: [],
  wf: { id: null, data: null },
  drag: null,
  preMute: null,
  vol: 0.8,
  loggingIn: false,
};

// ───────── утилиты ─────────
function fmt(ms) {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), r = s % 60;
  const rr = String(r).padStart(2, '0');
  return h ? `${h}:${String(m).padStart(2, '0')}:${rr}` : `${m}:${rr}`;
}
function compact(n) {
  if (n == null) return '';
  if (n >= 1e6) return (n / 1e6).toFixed(1).replace('.0', '') + ' млн';
  if (n >= 1e3) return Math.round(n / 1e3) + ' тыс.';
  return String(n);
}
function art(t, size = 'large') {
  const u = t?.artwork_url || t?.user?.avatar_url;
  return u ? u.replace('-large.', `-${size}.`) : '';
}
function toast(msg) {
  const el = document.createElement('div');
  el.className = 'toast';
  el.textContent = msg;
  $('#toasts').appendChild(el);
  setTimeout(() => el.remove(), 5500);
}
async function call(cmd, args) {
  try {
    return await invoke(cmd, args);
  } catch (e) {
    toast(typeof e === 'string' ? e : e?.message || 'Что-то пошло не так');
    return null;
  }
}
const curTrack = () => (S.p.index != null ? S.p.queue[S.p.index] : null);

// ───────── строки треков ─────────
function rowHTML(t, i) {
  const liked = S.liked.has(t.id);
  const img = art(t) ? `<img src="${esc(art(t))}" alt="" loading="lazy">` : '';
  return `<div class="row" data-i="${i}" data-id="${t.id}">
    <div class="cover">${img}<span class="ov">${icon('play')}</span></div>
    <div><div class="title">${esc(t.title)}</div><div class="artist">${esc(t.user?.username)}</div></div>
    <div class="plays">${t.playback_count != null ? esc(compact(t.playback_count)) : ''}</div>
    <button class="ico like${liked ? ' on' : ''}" data-act="like" aria-label="Нравится">${icon(liked ? 'heartOn' : 'heart')}</button>
    <div class="dur">${fmt(t.duration)}</div>
  </div>`;
}
function markRows() {
  const cur = curTrack();
  $$('.row').forEach(r => {
    const on = cur && Number(r.dataset.id) === cur.id;
    r.classList.toggle('current', !!on);
    $('.ov', r).innerHTML = icon(on && S.p.playing ? 'pause' : 'play');
  });
}
function fillList(box, page, fetchMore) {
  S.list = [...page.items];
  box.innerHTML = page.items.length ? page.items.map(rowHTML).join('') : '<p class="hint">Здесь пока пусто.</p>';
  markRows();
  setMore(box, page.next, fetchMore);
}
function setMore(box, next, fetchMore) {
  $('.more', box)?.remove();
  if (!next) return;
  const b = document.createElement('button');
  b.className = 'more';
  b.textContent = 'Показать ещё';
  b.onclick = async () => {
    b.disabled = true;
    const p = await fetchMore(next);
    if (!p) { b.disabled = false; return; }
    const start = S.list.length;
    S.list.push(...p.items);
    b.remove();
    box.insertAdjacentHTML('beforeend', p.items.map((t, i) => rowHTML(t, start + i)).join(''));
    markRows();
    setMore(box, p.items.length ? p.next : null, fetchMore);
  };
  box.appendChild(b);
}
const loginPrompt = text =>
  `<div class="empty"><p>${esc(text)}</p><button class="primary" data-act="login">Войти через SoundCloud</button></div>`;

// ───────── разделы ─────────
const views = {};

views.home = async el => {
  const tabs = [['charts', 'Чарты'], ['feed', 'Лента'], ['history', 'История']];
  el.innerHTML = `<header class="head"><h1>Главная</h1><div class="tabs">${tabs
    .map(([k, n]) => `<button data-tab="${k}" class="${S.homeTab === k ? 'on' : ''}">${n}</button>`)
    .join('')}</div></header><div id="list"></div>`;
  $$('.tabs button', el).forEach(b => (b.onclick = () => { S.homeTab = b.dataset.tab; show('home'); }));
  const kind = S.homeTab, box = $('#list', el);
  if (kind !== 'charts' && !S.auth.logged_in) {
    box.innerHTML = loginPrompt('Лента и история доступны после входа в аккаунт.');
    return;
  }
  box.innerHTML = '<p class="hint">Загрузка…</p>';
  const page = await call('home', { kind, cursor: null });
  if (S.view !== 'home' || S.homeTab !== kind) return;
  if (!page) { box.innerHTML = ''; return; }
  fillList(box, page, c => call('home', { kind, cursor: c }));
};

views.search = el => {
  el.innerHTML = `<header class="head"><h1>Поиск</h1></header>
    <form class="searchbar" id="sform"><input type="text" id="q" placeholder="Трек, исполнитель или жанр" value="${esc(S.query || '')}" autocomplete="off"><button class="primary" type="submit">Найти</button></form>
    <div id="list"></div>`;
  const box = $('#list', el), input = $('#q', el);
  input.focus();
  $('#sform', el).onsubmit = async e => {
    e.preventDefault();
    const q = input.value.trim();
    if (!q) return;
    S.query = q;
    box.innerHTML = '<p class="hint">Ищем…</p>';
    const page = await call('search', { query: q, offset: 0 });
    if (!page) { box.innerHTML = ''; return; }
    if (!page.items.length) { box.innerHTML = '<p class="hint">Ничего не нашлось. Попробуйте другой запрос.</p>'; S.list = []; return; }
    fillList(box, page, () => call('search', { query: q, offset: S.list.length }));
  };
  if (S.query) $('#sform', el).requestSubmit();
};

views.wave = el => {
  const on = S.p.wave && S.p.playing;
  el.innerHTML = `<section class="wave-hero"><h1>Моя волна</h1>
    <p>Бесконечный поток треков по вашим лайкам, недавним прослушиваниям и подпискам. Кнопки «нравится» и «не нравится» в плеере подстраивают подборку, а пропуск в первые секунды считается слабым «нет».</p>
    <button class="primary big" id="wave-go">${icon('wave')}${on ? 'Волна играет' : 'Включить волну'}</button>
    ${S.auth.logged_in ? '' : '<p class="hint">Без входа в аккаунт волна строится по чартам.</p>'}</section>`;
  $('#wave-go', el).onclick = async () => {
    const b = $('#wave-go');
    b.disabled = true;
    await call('wave_start');
    b.disabled = false;
  };
};

views.library = async el => {
  const tabs = [['likes', 'Лайки'], ['playlists', 'Плейлисты']];
  el.innerHTML = `<header class="head"><h1>Библиотека</h1><div class="tabs">${tabs
    .map(([k, n]) => `<button data-tab="${k}" class="${S.libTab === k ? 'on' : ''}">${n}</button>`)
    .join('')}</div></header><div id="list"></div>`;
  $$('.tabs button', el).forEach(b => (b.onclick = () => { S.libTab = b.dataset.tab; show('library'); }));
  const box = $('#list', el), tab = S.libTab;
  if (!S.auth.logged_in) { box.innerHTML = loginPrompt('Библиотека появится после входа в аккаунт.'); return; }
  box.innerHTML = '<p class="hint">Загрузка…</p>';
  if (tab === 'likes') {
    const page = await call('library_likes', { cursor: null });
    if (S.view !== 'library' || S.libTab !== tab) return;
    if (!page) { box.innerHTML = ''; return; }
    page.items.forEach(t => S.liked.add(t.id));
    fillList(box, page, c => call('library_likes', { cursor: c }));
  } else {
    const pls = await call('library_playlists');
    if (S.view !== 'library' || S.libTab !== tab) return;
    if (!pls) { box.innerHTML = ''; return; }
    box.className = 'grid';
    box.innerHTML = pls.length
      ? pls.map(p => `<button class="card" data-id="${p.id}" data-title="${esc(p.title)}">
          <div class="pic">${p.artwork_url ? `<img src="${esc(p.artwork_url.replace('-large.', '-t300x300.'))}" alt="" loading="lazy">` : ''}</div>
          <div class="n">${esc(p.title)}</div><div class="s">${p.track_count} тр., ${esc(p.author)}</div></button>`).join('')
      : '<p class="hint">Плейлистов пока нет.</p>';
    $$('.card', box).forEach(c => (c.onclick = () => show('playlist', { id: Number(c.dataset.id), title: c.dataset.title })));
  }
};

views.playlist = async (el, pl) => {
  el.innerHTML = `<header class="head"><button class="ghost" id="back">← Назад</button><h1>${esc(pl.title)}</h1><button class="primary" id="pl-play">Слушать</button></header><div id="list"><p class="hint">Загрузка…</p></div>`;
  $('#back', el).onclick = () => show('library');
  const tracks = await call('playlist_tracks', { id: pl.id });
  if (S.view !== 'playlist') return;
  const box = $('#list', el);
  if (!tracks) { box.innerHTML = ''; return; }
  fillList(box, { items: tracks, next: null });
  $('#pl-play', el).onclick = () => tracks.length && playFrom(0);
};

views.settings = async el => {
  const s = S.settings;
  const a = await call('auth_status');
  if (a) S.auth = a;
  const eqRow = (i, name) =>
    `<label><span>${name}</span><input type="range" min="-12" max="12" step="0.5" value="${s.eq[i]}" data-eq="${i}"><output>${s.eq[i]} дБ</output></label>`;
  el.innerHTML = `<header class="head"><h1>Настройки</h1></header>
  <section class="panel"><h2>Аккаунт</h2>
    <p class="hint">${S.auth.logged_in ? `Вы вошли как ${esc(S.auth.username)}.` : 'Вход выполняется на настоящей странице SoundCloud в отдельном окне. Пароль приложению не передаётся, токен сохраняется в хранилище ОС.'}</p>
    <p class="hint">Если вход через Google, Apple или Facebook в этом окне не открывается, войдите по почте и паролю.</p>
    <div class="actions">${S.auth.logged_in
      ? '<button class="ghost" data-act="logout">Выйти</button>'
      : '<button class="primary" data-act="login">Войти через SoundCloud</button>'}</div></section>
  <section class="panel"><h2>Внешний вид</h2>
    <label><span>Тема</span><select id="set-theme"><option value="dark">Тёмная</option><option value="light">Светлая</option></select></label>
    <label class="check"><input type="checkbox" id="set-tray"><span>Прятать окно в трей при закрытии</span></label></section>
  <section class="panel"><h2>Эквалайзер</h2>
    ${eqRow(0, 'Низкие, 120 Гц')}${eqRow(1, 'Средние, 1 кГц')}${eqRow(2, 'Высокие, 6 кГц')}
    <div class="actions"><button class="ghost" id="eq-reset">Сбросить</button></div></section>
  <section class="panel"><h2>Discord</h2>
    <label><span>Application ID</span><input type="text" id="set-discord" value="${esc(s.discord_app_id)}" placeholder="например, 123456789012345678"></label>
    <p class="hint">Создайте приложение на discord.com/developers, назовите его SoundCloud и вставьте Application ID. Если Discord не запущен, статус просто не показывается.</p></section>
  <section class="panel"><h2>Уведомления и кэш</h2>
    <label class="check"><input type="checkbox" id="set-notify"><span>Показывать уведомление при смене трека</span></label>
    <label><span>Размер кэша, МБ</span><input type="number" id="set-cache" min="50" step="50" value="${s.cache_mb}"></label>
    <div class="actions"><button class="ghost" id="cache-clear">Очистить кэш</button></div></section>
  <section class="panel"><h2>Вход через OAuth (необязательно)</h2>
    <p class="hint">Нужен собственный client_id приложения SoundCloud. В его настройках укажите redirect URI <code>${esc(S.auth.oauth_redirect || '')}</code>. Вход идёт через системный браузер по схеме Authorization Code + PKCE.</p>
    <label><span>client_id</span><input type="text" id="set-cid" value="${esc(s.oauth_client_id)}" autocomplete="off"></label>
    <label><span>client_secret</span><input type="password" id="set-secret" placeholder="хранится в хранилище ОС" autocomplete="off"></label>
    <label><span>Порт loopback</span><input type="number" id="set-port" min="1024" max="65535" value="${s.oauth_port}"></label>
    <div class="actions"><button class="ghost" id="oauth-save">Сохранить секрет</button><button class="primary" id="oauth-go">Войти через OAuth</button></div>
    <label><span>Код вручную</span><input type="text" id="oauth-code" placeholder="если браузер не вернулся в приложение" autocomplete="off"></label>
    <div class="actions"><button class="ghost" id="oauth-send">Отправить код</button></div></section>
  <section class="panel"><h2>Известные ограничения</h2><ul>
    <li>Играет mp3 128 кбит/с. Качество Go+ (AAC 256) использует fMP4-HLS, для него нужен ffmpeg-сайдкар.</li>
    <li>Треки только для подписчиков Go+ воспроизводятся фрагментом на 30 секунд.</li>
    <li>Медиа-клавиши работают в Windows и Linux (X11), на macOS пока нет.</li>
    <li>SoundCloud не поддерживает сторонние клиенты официально: сервис может изменить API.</li></ul></section>`;

  $('#set-theme', el).value = s.theme;
  $('#set-tray', el).checked = s.close_to_tray;
  $('#set-notify', el).checked = s.notifications;
  const save = async () => {
    S.settings = {
      ...S.settings,
      theme: $('#set-theme').value,
      close_to_tray: $('#set-tray').checked,
      notifications: $('#set-notify').checked,
      discord_app_id: $('#set-discord').value.trim(),
      cache_mb: Math.max(50, Math.round(Number($('#set-cache').value) || 500)),
      oauth_client_id: $('#set-cid').value.trim(),
      oauth_port: Math.round(Number($('#set-port').value)) || 17653,
    };
    applyTheme();
    await call('save_settings', { settings: S.settings });
  };
  $$('select, input[type="checkbox"], #set-discord, #set-cache, #set-cid, #set-port', el).forEach(i => i.addEventListener('change', save));

  $$('[data-eq]', el).forEach(r => {
    const out = r.nextElementSibling;
    const bands = () => $$('[data-eq]', el).map(x => Number(x.value));
    r.addEventListener('input', () => { out.textContent = `${r.value} дБ`; invoke('set_eq', { bands: bands(), persist: false }); });
    r.addEventListener('change', () => { S.settings.eq = bands(); invoke('set_eq', { bands: bands(), persist: true }); });
  });
  $('#eq-reset', el).onclick = () => {
    $$('[data-eq]', el).forEach(r => { r.value = 0; r.nextElementSibling.textContent = '0 дБ'; });
    S.settings.eq = [0, 0, 0];
    invoke('set_eq', { bands: [0, 0, 0], persist: true });
  };
  $('#cache-clear', el).onclick = async () => { await call('clear_cache'); toast('Кэш очищен'); };
  $('#oauth-save', el).onclick = async () => {
    await save();
    await call('set_oauth_secret', { secret: $('#set-secret').value });
    $('#set-secret').value = '';
    toast('Секрет сохранён в хранилище ОС');
  };
  $('#oauth-go', el).onclick = async () => {
    await save();
    toast('Открываем браузер для входа…');
    await call('auth_oauth_login');
  };
  $('#oauth-send', el).onclick = async () => {
    const code = $('#oauth-code').value.trim();
    if (code) await call('auth_oauth_code', { code });
  };
};

function show(name, arg) {
  S.view = name;
  $$('#side .nav button').forEach(b => b.classList.toggle('active', b.dataset.view === (name === 'playlist' ? 'library' : name)));
  const el = $('#view');
  el.scrollTop = 0;
  el.innerHTML = '';
  views[name](el, arg);
}

// ───────── аккаунт ─────────
async function loadAuth() {
  const a = await call('auth_status');
  if (a) S.auth = a;
  renderAccount();
}
async function loadLiked() {
  S.liked = new Set((await call('liked_ids')) || []);
}
function renderAccount() {
  const box = $('#account');
  if (S.auth.logged_in) {
    const img = S.auth.avatar ? `<img src="${esc(S.auth.avatar)}" alt="">` : '<span class="ph"></span>';
    box.innerHTML = `<div class="me">${img}<div><div class="name">${esc(S.auth.username)}</div><button class="link" data-act="logout">Выйти</button></div></div>`;
  } else {
    box.innerHTML = '<button class="ghost" data-act="login">Войти</button>';
  }
}
async function login() {
  if (S.loggingIn) return;
  S.loggingIn = true;
  toast('Войдите в открывшемся окне SoundCloud');
  await call('auth_web_login');
  S.loggingIn = false;
}

// ───────── плеер ─────────
function applyTheme() {
  document.documentElement.dataset.theme = S.settings?.theme === 'light' ? 'light' : 'dark';
  drawWave();
}
function setIcons() {
  $$('[data-icon]').forEach(i => (i.innerHTML = icon(i.dataset.icon)));
  $('#b-shuffle').innerHTML = icon('shuffle');
  $('#b-prev').innerHTML = icon('prev');
  $('#b-next').innerHTML = icon('next');
  $('#b-repeat').insertAdjacentHTML('afterbegin', icon('repeat'));
  $('#b-queue').innerHTML = icon('queue');
  $('#w-like').innerHTML = icon('up');
  $('#w-dislike').innerHTML = icon('down');
}
function renderPlayer() {
  const t = curTrack(), p = S.p;
  $('#p-title').textContent = t ? t.title : 'Ничего не играет';
  $('#p-artist').textContent = t ? (t.user?.username || '') : 'Выберите трек или включите волну';
  const src = t ? art(t) : '';
  $('#p-art').innerHTML = src ? `<img src="${esc(src)}" alt="">` : '';
  const liked = t && S.liked.has(t.id);
  $('#p-like').innerHTML = icon(liked ? 'heartOn' : 'heart');
  $('#p-like').classList.toggle('on', !!liked);
  $('#p-like').hidden = !t;
  $('#b-play').innerHTML = icon(p.playing ? 'pause' : 'play');
  $('#b-shuffle').classList.toggle('on', p.shuffle);
  $('#b-repeat').classList.toggle('on', p.repeat > 0);
  $('#rep-badge').hidden = p.repeat !== 2;
  $('#w-like').hidden = $('#w-dislike').hidden = !p.wave;
  $('#t-dur').textContent = t ? fmt(t.duration) : '0:00';
  document.title = t ? `${t.title} · ${t.user?.username || ''}` : 'SoundCloud';
  markRows();
  if (!$('#queue').hidden) renderQueue();
  if (t && t.id !== S.wf.id) loadWave(t);
  if (!t) { S.wf = { id: null, data: null }; drawWave(); }
}
function renderQueue() {
  const box = $('#queue-list');
  box.innerHTML = S.p.queue
    .map((t, i) => `<button class="q${i === S.p.index ? ' current' : ''}" data-i="${i}">${art(t) ? `<img src="${esc(art(t))}" alt="" loading="lazy">` : '<span class="ph"></span>'}
      <div><div class="t">${esc(t.title)}</div><div class="a">${esc(t.user?.username)}</div></div></button>`)
    .join('');
  $('.current', box)?.scrollIntoView({ block: 'nearest' });
}
async function loadWave(t) {
  S.wf = { id: t.id, data: null };
  drawWave();
  if (!t.waveform_url) return;
  try {
    const d = await invoke('waveform', { url: t.waveform_url });
    if (S.wf.id === t.id) { S.wf.data = d; drawWave(); }
  } catch (_) { /* без waveform рисуем ровные столбики */ }
}
function drawWave() {
  const c = $('#wf');
  if (!c) return;
  const dpr = window.devicePixelRatio || 1;
  const w = c.clientWidth, h = c.clientHeight;
  if (!w) return;
  if (c.width !== Math.round(w * dpr) || c.height !== Math.round(h * dpr)) { c.width = Math.round(w * dpr); c.height = Math.round(h * dpr); }
  const g = c.getContext('2d');
  g.setTransform(dpr, 0, 0, dpr, 0, 0);
  g.clearRect(0, 0, w, h);
  const css = getComputedStyle(document.documentElement);
  const accent = css.getPropertyValue('--accent').trim(), bar = css.getPropertyValue('--bar').trim(), refl = css.getPropertyValue('--bar-refl').trim();
  const t = curTrack();
  const dur = t ? t.duration : 0;
  const frac = S.drag != null ? S.drag : dur ? Math.min(1, S.pos / dur) : 0;
  const bw = 3, gap = 1.5, n = Math.max(1, Math.floor(w / (bw + gap)));
  const base = Math.round(h * 0.68), top = base - 2, bot = h - base;
  const d = S.wf.data;
  for (let i = 0; i < n; i++) {
    const v = d && d.length ? d[Math.min(d.length - 1, Math.floor((i / n) * d.length))] / 255 : 0.28;
    const bh = Math.max(2, v * top);
    const x = i * (bw + gap);
    const played = (i + 0.5) / n <= frac;
    g.fillStyle = played ? accent : bar;
    g.fillRect(x, base - bh, bw, bh);
    g.fillStyle = played ? accent + '55' : refl;
    g.fillRect(x, base + 1, bw, Math.min(bot - 1, bh * 0.45));
  }
}
function updateProgress() {
  const t = curTrack();
  $('#t-pos').textContent = fmt(S.drag != null && t ? S.drag * t.duration : S.pos);
  drawWave();
}
function playFrom(i) {
  const cur = curTrack();
  const t = S.list[i];
  if (cur && t && cur.id === t.id && S.p.queue.length) { call('toggle_play'); return; }
  call('play_tracks', { tracks: S.list, index: i, wave: false });
}
async function toggleLike(t) {
  if (!t) return;
  if (!S.auth.logged_in) { toast('Войдите в аккаунт, чтобы ставить лайки'); return; }
  const like = !S.liked.has(t.id);
  like ? S.liked.add(t.id) : S.liked.delete(t.id);
  refreshLikes();
  try {
    await invoke('toggle_like', { track: t, like });
  } catch (e) {
    like ? S.liked.delete(t.id) : S.liked.add(t.id); // откатываем
    refreshLikes();
    toast(typeof e === 'string' ? e : 'Не удалось изменить лайк');
  }
}
function refreshLikes() {
  $$('.row').forEach(r => {
    const on = S.liked.has(Number(r.dataset.id));
    const b = $('.like', r);
    b.classList.toggle('on', on);
    b.innerHTML = icon(on ? 'heartOn' : 'heart');
  });
  renderPlayer();
}
function setVolume(v, persist) {
  S.vol = Math.min(1, Math.max(0, v));
  $('#vol').value = Math.round(S.vol * 100);
  $('#b-mute').innerHTML = icon(S.vol === 0 ? 'mute' : 'vol');
  invoke('set_volume', { volume: S.vol, persist });
  if (persist && S.settings) S.settings.volume = S.vol;
}
function seekBy(ms) {
  const t = curTrack();
  if (!t) return;
  call('seek', { ms: Math.round(Math.min(t.duration - 500, Math.max(0, S.pos + ms))) });
}

// ───────── события интерфейса ─────────
document.addEventListener('click', e => {
  const act = e.target.closest('[data-act]');
  if (act) {
    const a = act.dataset.act;
    if (a === 'login') { login(); return; }
    if (a === 'logout') { call('auth_logout'); return; }
    if (a === 'like') {
      e.stopPropagation();
      const row = act.closest('.row');
      toggleLike(S.list[Number(row.dataset.i)]);
      return;
    }
  }
  const row = e.target.closest('.row');
  if (row) playFrom(Number(row.dataset.i));
});
$$('#side .nav button').forEach(b => (b.onclick = () => show(b.dataset.view)));
$('#b-play').onclick = () => call('toggle_play');
$('#b-next').onclick = () => call('next_track');
$('#b-prev').onclick = () => call('prev_track');
$('#b-shuffle').onclick = () => call('set_shuffle', { on: !S.p.shuffle });
$('#b-repeat').onclick = () => call('cycle_repeat');
$('#p-like').onclick = () => toggleLike(curTrack());
$('#w-like').onclick = () => { call('wave_feedback', { kind: 'like' }); if (curTrack()) { S.liked.add(curTrack().id); refreshLikes(); } };
$('#w-dislike').onclick = () => call('wave_feedback', { kind: 'dislike' });
$('#b-queue').onclick = () => { const q = $('#queue'); q.hidden = !q.hidden; if (!q.hidden) renderQueue(); };
$('#queue-close').onclick = () => ($('#queue').hidden = true);
$('#queue-list').onclick = e => {
  const q = e.target.closest('.q');
  if (q) call('play_index', { index: Number(q.dataset.i) });
};
$('#vol').addEventListener('input', e => setVolume(Number(e.target.value) / 100, false));
$('#vol').addEventListener('change', e => setVolume(Number(e.target.value) / 100, true));
$('#b-mute').onclick = () => {
  if (S.vol > 0) { S.preMute = S.vol; setVolume(0, true); } else setVolume(S.preMute || 0.8, true);
};

// перемотка по waveform
const wf = $('#wf');
const fracAt = e => { const r = wf.getBoundingClientRect(); return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)); };
wf.addEventListener('pointerdown', e => {
  if (!curTrack()) return;
  wf.setPointerCapture(e.pointerId);
  S.drag = fracAt(e);
  updateProgress();
});
wf.addEventListener('pointermove', e => { if (S.drag != null) { S.drag = fracAt(e); updateProgress(); } });
wf.addEventListener('pointerup', e => {
  if (S.drag == null) return;
  const t = curTrack(), f = fracAt(e);
  S.drag = null;
  if (t) { S.pos = f * t.duration; call('seek', { ms: Math.round(S.pos) }); }
  updateProgress();
});
window.addEventListener('resize', drawWave);

window.addEventListener('keydown', e => {
  if (/^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName)) return;
  const ctrl = e.ctrlKey || e.metaKey;
  switch (e.code) {
    case 'Space': e.preventDefault(); call('toggle_play'); break;
    case 'ArrowRight': e.preventDefault(); ctrl ? call('next_track') : seekBy(5000); break;
    case 'ArrowLeft': e.preventDefault(); ctrl ? call('prev_track') : seekBy(-5000); break;
    case 'ArrowUp': e.preventDefault(); setVolume(S.vol + 0.05, true); break;
    case 'ArrowDown': e.preventDefault(); setVolume(S.vol - 0.05, true); break;
    case 'KeyM': $('#b-mute').click(); break;
    case 'KeyL': toggleLike(curTrack()); break;
    default:
  }
});

// ───────── события бэкенда ─────────
listen('player-state', e => {
  const prevId = curTrack()?.id;
  S.p = e.payload;
  if (curTrack()?.id !== prevId) { S.pos = 0; S.drag = null; }
  renderPlayer();
  updateProgress();
});
listen('progress', e => {
  if (S.drag == null) { S.pos = e.payload.pos; updateProgress(); }
});
listen('toast', e => toast(e.payload));
listen('auth-changed', async () => {
  await loadAuth();
  await loadLiked();
  if (S.view !== 'search' && S.view !== 'playlist') show(S.view);
  toast(S.auth.logged_in ? `Вы вошли как ${S.auth.username}` : 'Вы вышли из аккаунта');
});

(async function init() {
  setIcons();
  S.settings = await invoke('get_settings');
  applyTheme();
  S.vol = S.settings.volume;
  $('#vol').value = Math.round(S.vol * 100);
  $('#b-mute').innerHTML = icon(S.vol === 0 ? 'mute' : 'vol');
  await loadAuth();
  loadLiked().then(refreshLikes);
  show('home');
  invoke('player_state');
})();
