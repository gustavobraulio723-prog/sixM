// multiSIX launcher: interface HTML (WebView2) no visual plus-a.
// O 6M.exe manda o estado ({type:"state", ...} em src/ui.cpp webState) e recebe comandos (webCommand).
(() => {
'use strict';
const $ = (id) => document.getElementById(id);
const I = window.ICONS || {};
const wv = window.chrome && window.chrome.webview;
const qs = new URLSearchParams(location.search);
const esc = (t) => String(t == null ? '' : t).replace(/[&<>"']/g, (c) => ({'&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'}[c]));
const clamp = (x, a, b) => Math.max(a, Math.min(b, x));
const L = window.I18N || {t: (k) => k, set: () => false, apply() {}, lang: 'en', LANGS: []};
const t = L.t;
function send(cmd, o) {
  const m = Object.assign({cmd}, o || {});
  if (wv) wv.postMessage(m);
  else if (window.MOCK) window.MOCK.cmd(m);
}
document.querySelectorAll('[data-icon]').forEach((e) => { e.outerHTML = I[e.dataset.icon] || ''; });
if (qs.has('still')) document.documentElement.classList.add('still');

// ---------------------------------------------------------------- palco 1920x1080 escalado
const stage = $('stage');
function fit() {
  const w = innerWidth, h = innerHeight, s = Math.min(w / 1920, h / 1080);
  stage.style.width = '1920px'; stage.style.height = '1080px';
  stage.style.transform = `translate(${(w - 1920 * s) / 2}px,${(h - 1080 * s) / 2}px) scale(${s})`;
}
addEventListener('resize', fit); fit();

// ---------------------------------------------------------------- janela sem borda
document.querySelectorAll('[data-ht]').forEach((e) => e.addEventListener('mousedown', (ev) => {
  if (ev.button === 0) { ev.preventDefault(); send('drag', {ht: +e.dataset.ht}); }
}));
document.querySelector('.drag').addEventListener('dblclick', () => send('max'));
document.querySelectorAll('[data-win]').forEach((b) => b.addEventListener('click', () => send(b.dataset.win)));

// ---------------------------------------------------------------- dados
const POOL = ['costa', 'morro', 'drift', 'baixada', 'livre', 'capital', 'distrito', 'folhas', 'palmas', 'por-do-sol', 'porto', 'trilhas'];
const hash = (s) => { let h = 2166136261; for (const c of String(s)) h = Math.imul(h ^ c.charCodeAt(0), 16777619) >>> 0; return h; };
const imgOf = (r) => (r && r.img) || POOL[hash(r ? r.name + r.key : '') % POOL.length];
const CATS = [['rp', 'cat_rp', /(^|\W)(rp|roleplay|role-play)(\W|$)/i], ['race', 'cat_race', /(race|corrida|drift|racing|course)/i],
  ['free', 'cat_free', /(freeroam|free roam|livre|sandbox)/i], ['pvp', 'cat_pvp', /(pvp|deathmatch|(^|\W)dm(\W|$)|tdm|combate)/i]];
function catOf(r) {
  for (const t of r.tags || []) for (const c of CATS) if (c[2].test(t)) return c;
  return null;
}
const catLabel = (r) => { const c = catOf(r); return c ? t(c[1]) : ((r.tags && r.tags[0]) || t('cat_server')); };
const pingLevel = (r) => r.online !== 1 || r.ms < 0 ? 0 : r.ms < 40 ? 4 : r.ms < 80 ? 3 : r.ms < 150 ? 2 : 1;
const pct = (r) => r.max > 0 ? clamp(r.players / r.max, 0, 1) : 0;

let S = null; // último estado do 6M.exe
const U = {page: 'home', filter: 'all', tab: 'all', sort: 'players', q: '', sel: '', sec: 'conta', prevPage: 'home'};

function baseRows() { return (S && S.rows) || []; }
function homeRows() {
  let rows = baseRows().filter((r) => !r.direct);
  if (U.filter !== 'all') rows = rows.filter((r) => { const c = catOf(r); return c && c[0] === U.filter; });
  return rows.slice().sort((a, b) => (b.fav - a.fav) || (b.players - a.players) || (b.online - a.online));
}
function listRows() {
  let rows = baseRows();
  if (U.tab === 'fav') rows = rows.filter((r) => r.fav);
  else if (U.tab === 'hist') { const h = (S && S.history) || []; rows = h.map((k) => rows.find((r) => r.key === k)).filter(Boolean); }
  else if (U.tab !== 'all') rows = rows.filter((r) => { const c = catOf(r); return c && c[0] === U.tab; });
  else rows = rows.filter((r) => !r.direct);
  const q = U.q.trim().toLowerCase();
  if (q) rows = rows.filter((r) => (r.name + ' ' + r.key + ' ' + (r.tags || []).join(' ')).toLowerCase().includes(q));
  if (U.tab !== 'hist') rows = rows.slice().sort((a, b) => {
    if (a.fav !== b.fav) return b.fav - a.fav;
    if (U.sort === 'ping') return (a.online === 1 && a.ms >= 0 ? a.ms : 1e9) - (b.online === 1 && b.ms >= 0 ? b.ms : 1e9);
    if (U.sort === 'name') return a.name.localeCompare(b.name, L.lang);
    return (b.players - a.players) || (b.online - a.online);
  });
  return rows;
}
function featured(rows) {
  const all = baseRows();
  const k = U.sel || (S && (S.selKey || S.homeKey));
  return all.find((r) => r.key === k) || rows[0] || all[0] || null;
}
function select(key) {
  if (!key || key === U.sel) return;
  U.sel = key;
  send('select', {key});
  render();
}

// ---------------------------------------------------------------- páginas
const PAGES = {home: $('p-home'), servers: $('p-servers'), settings: $('p-settings'), connect: $('p-connect')};
function go(page, opts) {
  opts = opts || {};
  if (opts.tab) U.tab = opts.tab;
  if (opts.sec) U.sec = opts.sec;
  if (page !== U.page) {
    const old = PAGES[U.page], nu = PAGES[page];
    if (page === 'connect') U.prevPage = U.page;
    old.classList.remove('on', 'enter'); old.classList.add('leave');
    setTimeout(() => old.classList.remove('leave'), 300);
    nu.classList.remove('leave'); nu.classList.add('on', 'enter');
    U.page = page;
    sig.list = sig.side = sig.settings = sig.home = sig.tiles = '';
    if (page === 'servers') $('sv-list').classList.remove('settled');
    if (page === 'settings') sig.sec = '';
  }
  const bg = $('bg');
  bg.classList.toggle('dim', page === 'servers' || page === 'settings');
  bg.classList.toggle('c-bg', page === 'connect');
  document.querySelectorAll('.nav a').forEach((a) => {
    const on = a.dataset.go === page && (page !== 'servers' || a.dataset.tab === (U.tab === 'fav' || U.tab === 'hist' ? U.tab : 'all'));
    if (on) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current');
  });
  ['.top .search', '.top .nav', '.top .iconbtn'].forEach((q) => { document.querySelector(q).style.visibility = page === 'connect' ? 'hidden' : ''; });
  render();
}
document.addEventListener('click', (e) => {
  const g = e.target.closest('[data-go]');
  if (!g) return;
  e.preventDefault();
  go(g.dataset.go, {tab: g.dataset.tab, sec: g.dataset.sec});
});

// ---------------------------------------------------------------- fundo (troca suave)
let bgName = '';
function setBg(name) {
  if (name === bgName) return;
  bgName = name;
  const bg = $('bg'), cur = bg.querySelectorAll('img');
  const img = document.createElement('img');
  img.width = 1920; img.height = 1080; img.alt = '';
  img.src = `plus-a/img/${name}-wide.jpg`;
  bg.insertBefore(img, bg.querySelector('.dimmer'));
  cur.forEach((o) => { if (o.getAttribute('src')) { o.classList.add('old'); setTimeout(() => o.remove(), 1000); } else o.remove(); });
}

// ---------------------------------------------------------------- botão principal (ação real do launcher)
function action() {
  if (!S) return {label: t('act_wait'), enabled: false, play: false};
  const a = S.action || {};
  if (a.kind === 4) return {label: t('act_play'), enabled: true, play: true};
  const map = {3: S.st === 'update' ? 'act_update' : S.st === 'repair' ? 'act_repair' : 'act_install', 2: 'act_locate', 1: 'act_verify'};
  if (map[a.kind]) return {label: t(map[a.kind]), enabled: !!a.enabled, play: false, hint: a.hint};
  if (S.launching) return {label: t('act_opening'), enabled: false, play: false};
  return {label: t(S.st === 'ready' ? 'act_play' : 'act_wait'), enabled: false, play: false};
}
function doPlay(key) {
  if (!key) return;
  send('play', {key});
}

// ---------------------------------------------------------------- INÍCIO
const sig = {};
const CHIPS_HOME = [['all', 'chip_all'], ['rp', 'cat_rp'], ['race', 'cat_race'], ['free', 'cat_free'], ['pvp', 'cat_pvp']];
function chipsHTML(list, cur) { return list.map(([k, l]) => `<button class="chip" data-f="${k}" aria-pressed="${k === cur}">${esc(t(l))}</button>`).join(''); }
$('h-chips').addEventListener('click', (e) => { const b = e.target.closest('[data-f]'); if (b) { U.filter = b.dataset.f; sig.tiles = ''; $('tiles').classList.add('flip'); render(); } });

function fitTitle(el, max, width) { // diminui o título até caber (nomes longos de servidor)
  const sp = el.querySelector('.mask>span') || el;
  el.style.fontSize = max + 'px';
  sp.style.display = 'inline-block';
  let s = max;
  while (sp.offsetWidth > width && s > 70) { s -= 4; el.style.fontSize = s + 'px'; }
  sp.style.display = '';
}
document.fonts && document.fonts.ready.then(() => { sig.hero = sig.hero ? '#' : ''; if (S) render(); });
function retrigger(el, cls) { el.classList.remove(cls); void el.offsetWidth; el.classList.add(cls); }

function tileHTML(r, i, cur) {
  return `<li><button class="tile" data-key="${esc(r.key)}"${cur ? ' aria-current="true"' : ''} style="--n:${i}"><img src="plus-a/img/${imgOf(r)}-tile.jpg" width="272" height="172" alt=""><span class="in"><span class="tag">${esc(catLabel(r))}</span>${r.fav ? `<span class="fav" aria-label="${esc(t('fav'))}">${I.star}</span>` : ''}<h3>${esc(r.name)}</h3><span class="meta num"><span>${I.users}${r.players}/${r.max}</span><i class="cap" style="--p:${pct(r).toFixed(2)}"></i><span>${I.ping}${r.online === 1 && r.ms >= 0 ? r.ms + ' ms' : esc(t('x_offline'))}</span></span></span></button></li>`;
}
function renderHome() {
  const rows = homeRows(), f = featured(rows);
  const act = action();
  // destaque
  const hk = (f ? JSON.stringify([f.key, f.name, f.desc]) : 'none') + L.lang;
  if (hk !== sig.hero) {
    const first = !sig.hero;
    sig.hero = hk;
    $('h-title').textContent = f ? f.name : t('home_none');
    fitTitle($('t'), 164, 1060);
    $('h-lede').textContent = f ? (f.desc || t('home_lede_default', f.key)) : t('home_lede_empty');
    if (!first) retrigger($('hero'), 'swap');
    setBg(f ? imgOf(f) : 'costa');
  }
  $('h-kicker').textContent = t(f && f.key === (S && S.lastServer) ? 'home_last' : 'home_featured');
  $('h-pl').innerHTML = f ? `${f.players}<small>/${f.max}</small>` : '0<small>/0</small>';
  $('h-ms').innerHTML = f && f.online === 1 && f.ms >= 0 ? `${f.ms}<small> ms</small>` : (f && f.online === 0 ? 'OFF' : '—');
  $('h-x').textContent = f ? t(f.password ? 'x_password' : f.online === 0 ? 'x_offline' : 'x_open') : '—';
  $('h-xs').textContent = f ? ((f.tags || []).slice(0, 2).join(', ') || catLabel(f)) : '—';
  const play = $('h-play');
  $('h-playlbl').textContent = act.label;
  play.disabled = !act.enabled || !f && act.play;
  play.classList.toggle('busy', !!(S && (S.busy || S.launching)));
  play.title = act.hint || '';
  const fav = $('h-fav');
  fav.setAttribute('aria-pressed', f && f.fav ? 'true' : 'false');
  fav.disabled = !f;
  // trilho
  const chipsSig = U.filter + L.lang;
  if (chipsSig !== sig.chips) { sig.chips = chipsSig; $('h-chips').innerHTML = chipsHTML(CHIPS_HOME, U.filter); }
  let i = Math.max(0, rows.findIndex((r) => f && r.key === f.key));
  // como no mockup: o selecionado abre largo; mostra 5 cartões a partir dele (ou o fim da lista)
  const start = clamp(i, 0, Math.max(0, rows.length - 5));
  const vis = rows.slice(start, start + 5);
  const ts = JSON.stringify(vis.map((r) => [r.key, r.name, r.players, r.max, r.ms, r.online, r.fav, f && r.key === f.key])) + L.lang;
  if (ts !== sig.tiles) {
    sig.tiles = ts;
    $('tiles').innerHTML = vis.length ? vis.map((r, n) => tileHTML(r, n, f && r.key === f.key)).join('')
      : `<li class="empty-rail">${esc(t(S && S.rows && S.rows.length ? 'rail_empty_filter' : 'rail_searching'))}</li>`;
  }
  // rodapé
  const on = baseRows().filter((r) => r.online === 1 && !r.direct).length;
  $('h-ver').innerHTML = S && S.st !== 'ready' && S.status ? `<span class="status-dot"></span>${esc(S.status)}`
    : esc(t(on === 1 ? 'foot_online1' : 'foot_online', on));
}
$('tiles').addEventListener('click', (e) => { const t = e.target.closest('.tile'); if (t) select(t.dataset.key); });
$('tiles').addEventListener('dblclick', (e) => { const t = e.target.closest('.tile'); if (t) doPlay(t.dataset.key); });
$('tiles').addEventListener('animationend', () => $('tiles').classList.remove('flip'));
$('h-play').addEventListener('click', () => { const f = featured(homeRows()); doPlay(f && f.key); });
$('h-fav').addEventListener('click', () => { const f = featured(homeRows()); if (f) { toggleFav(f.key); retrigger($('h-fav'), 'pop'); } });
function toggleFav(key) {
  const r = baseRows().find((x) => x.key === key);
  if (r) r.fav = !r.fav; // otimista; o próximo estado confirma
  send('fav', {key});
  render();
}

// ---------------------------------------------------------------- notícias (remoto, com cópia local)
// cada notícia pode trazer o texto de outro idioma: {"title","text","label", "en": {"title","text","label"}, "fr": {...}}
let newsList = [];
function renderNews(list) {
  if (list) newsList = list;
  $('news').innerHTML = (newsList || []).slice(0, 2).map((n0) => {
    const n = Object.assign({}, n0, n0[L.lang] || (L.lang !== 'pt' && n0.en) || {});
    return `<a${n.url ? ` data-url="${esc(n.url)}"` : ''}><time>${esc(n.label || n.date || '')}</time><span><b>${esc(n.title)}</b><p>${esc(n.text)}</p></span></a>`;
  }).join('');
}
$('news').addEventListener('click', (e) => { const a = e.target.closest('[data-url]'); if (a) send('openUrl', {url: a.dataset.url}); });
(function loadNews() {
  const local = () => fetch('news.json').then((r) => r.json()).then(renderNews).catch(() => {});
  if (window.MOCK_NEWS) { renderNews(window.MOCK_NEWS); return; }
  if (qs.has('localnews') || !wv) { local(); return; }
  const ctl = new AbortController();
  setTimeout(() => ctl.abort(), 4000);
  fetch('https://raw.githubusercontent.com/gustavobraulio723-prog/sixM/main/hosting/news.json', {signal: ctl.signal, cache: 'no-store'})
    .then((r) => r.ok ? r.json() : Promise.reject()).then((j) => Array.isArray(j) && j.length ? renderNews(j) : local()).catch(local);
})();

// ---------------------------------------------------------------- SERVIDORES (lista vertical)
const CHIPS_SV = [['all', 'chip_all'], ['fav', 'nav_fav'], ['hist', 'nav_hist'], ['rp', 'cat_rp'], ['race', 'cat_race'], ['free', 'cat_free'], ['pvp', 'cat_pvp']];
function placeKnob(seg) {
  const on = seg.querySelector('[aria-pressed=true]'), k = seg.querySelector('.knob');
  if (on && k) { k.style.width = on.offsetWidth + 'px'; k.style.transform = `translateX(${on.offsetLeft}px)`; }
}
$('sv-chips').addEventListener('click', (e) => {
  const b = e.target.closest('[data-f]'); if (!b) return;
  U.tab = b.dataset.f; $('sv-list').classList.remove('settled'); sig.list = ''; go('servers');
});
$('sv-sort').addEventListener('click', (e) => {
  const b = e.target.closest('[data-sort]'); if (!b) return;
  U.sort = b.dataset.sort;
  $('sv-sort').querySelectorAll('[data-sort]').forEach((x) => x.setAttribute('aria-pressed', x === b));
  placeKnob($('sv-sort')); sig.list = ''; render();
});
function rowHTML(r, i, cur) {
  const tags = [];
  tags.push(`<span>${esc(catLabel(r))}</span>`);
  (r.tags || []).filter((t) => t.toLowerCase() !== catLabel(r).toLowerCase()).slice(0, 3).forEach((t) => tags.push(`<span>${esc(t)}</span>`));
  if (r.password) tags.push(`<span class="lock">${esc(t('x_password'))}</span>`);
  if (r.online === 0) tags.push(`<span class="lock">${esc(t('x_offline'))}</span>`);
  const p = pct(r);
  return `<div class="srow" role="button" tabindex="-1" data-key="${esc(r.key)}"${cur ? ' aria-current="true"' : ''} style="--n:${Math.min(i, 12)}">
<span class="ix num">${String(i + 1).padStart(2, '0')}</span>
<span class="th"><img src="plus-a/img/${imgOf(r)}-tile.jpg" alt="" loading="lazy"></span>
<span class="nm"><h3>${esc(r.name)}</h3><span class="tg">${tags.join('')}</span></span>
<span class="pl"><b class="num">${r.players}<small>/${r.max || '—'}</small></b><span class="meter${p > .92 ? ' full' : ''}"><i style="--p:${p.toFixed(3)}"></i></span></span>
<span class="png num${r.online === 1 ? '' : ' off'}"><span class="bars" data-l="${pingLevel(r)}"><i></i><i></i><i></i><i></i></span>${r.online === 1 && r.ms >= 0 ? r.ms + ' ms' : r.online === 0 ? 'off' : '…'}</span>
<button class="star${r.fav ? ' on' : ''}" data-fav="${esc(r.key)}" aria-label="${esc(t('fav'))}">${I.star}</button>
<button class="go" data-play="${esc(r.key)}">${esc(t('act_play'))} ${I.arrow}</button></div>`;
}
function renderServers() {
  const rows = listRows();
  const f = rows.find((r) => r.key === (U.sel || (S && S.selKey))) || rows[0] || null;
  const on = baseRows().filter((r) => r.online === 1 && !r.direct);
  $('sv-count').innerHTML = t('sv_count', on.length, on.reduce((a, r) => a + r.players, 0));
  const cs = U.tab + L.lang;
  if (cs !== sig.svchips) { sig.svchips = cs; $('sv-chips').innerHTML = chipsHTML(CHIPS_SV, U.tab); }
  placeKnob($('sv-sort'));
  const ls = JSON.stringify([U.tab, U.sort, U.q, rows.map((r) => [r.key, r.name, r.players, r.max, r.ms, r.online, r.fav, r.tags]), f && f.key, L.lang]);
  if (ls !== sig.list) {
    const list = $('sv-list');
    const keep = list.scrollTop;
    sig.list = ls;
    list.innerHTML = rows.length ? rows.map((r, i) => rowHTML(r, i, f && r.key === f.key)).join('')
      : `<div class="sv-empty"><b>${esc(t(U.tab === 'fav' ? 'sv_empty_fav_t' : U.tab === 'hist' ? 'sv_empty_hist_t' : U.q ? 'sv_empty_q_t' : 'sv_empty_t'))}</b>${esc(t(U.tab === 'fav' ? 'sv_empty_fav' : U.tab === 'hist' ? 'sv_empty_hist' : U.q ? 'sv_empty_q' : 'sv_empty'))}</div>`;
    list.scrollTop = keep;
    if (!list.classList.contains('settled')) setTimeout(() => list.classList.add('settled'), 1400);
  }
  const ss = JSON.stringify([f, action(), S && S.busy, L.lang]);
  if (ss !== sig.side) {
    sig.side = ss;
    const act = action();
    $('sv-side').innerHTML = f ? `
<div class="pic"><img src="plus-a/img/${imgOf(f)}-wide.jpg" alt=""><div class="in"><p class="kicker">${esc(catLabel(f))}${f.version ? ' · v' + esc(f.version) : ''}</p><h2>${esc(f.name)}</h2></div></div>
<p class="desc">${esc(f.desc || t('sv_nodesc'))}</p>
<div class="grid"><div style="--n:0"><b class="num">${f.players}<small>/${f.max || '—'}</small></b><span>${esc(t('stat_players'))}</span></div>
<div style="--n:1"><b class="num">${f.online === 1 && f.ms >= 0 ? f.ms + '<small> ms</small>' : f.online === 0 ? 'OFF' : '—'}</b><span>${esc(t('stat_ping'))}</span></div>
<div style="--n:2"><b>${esc(t(f.password ? 'x_password' : 'x_open'))}</b><span>${esc(f.key)}</span></div></div>
<div class="who">${(f.names || []).slice(0, 14).map((n, i) => `<span style="--n:${i}">${esc(n)}</span>`).join('')}</div>
<div class="acts"><button class="play" data-play="${esc(f.key)}"${act.enabled ? '' : ' disabled'}><span>${esc(act.label)}</span><kbd>Enter</kbd></button>
<button class="ghost" data-fav="${esc(f.key)}" aria-pressed="${f.fav}">${I.star}${esc(t('fav'))}</button></div>
<form class="direct" id="direct"><input name="addr" placeholder="${esc(t('sv_direct_ph'))}" autocomplete="off" spellcheck="false"><button>${esc(t('sv_connect'))}</button></form>`
      : `<div class="sv-empty"><b>${esc(t('sv_direct_t'))}</b>${esc(t('sv_direct_text'))}</div><form class="direct" id="direct"><input name="addr" placeholder="127.0.0.1:30120" autocomplete="off" spellcheck="false"><button>${esc(t('sv_connect'))}</button></form>`;
  }
  $('sv-ver').innerHTML = S && S.st !== 'ready' && S.status ? `<span class="status-dot"></span>${esc(S.status)}` : esc(t('sv_inlist', rows.length));
}
$('p-servers').addEventListener('click', (e) => {
  const fv = e.target.closest('[data-fav]');
  if (fv) { e.stopPropagation(); toggleFav(fv.dataset.fav); const st = $('sv-list').querySelector(`[data-fav="${CSS.escape(fv.dataset.fav)}"]`); if (st) retrigger(st, 'pop'); return; }
  const pl = e.target.closest('[data-play]');
  if (pl) { doPlay(pl.dataset.play); return; }
  const r = e.target.closest('.srow');
  if (r) select(r.dataset.key);
});
$('p-servers').addEventListener('dblclick', (e) => { const r = e.target.closest('.srow'); if (r) doPlay(r.dataset.key); });
$('p-servers').addEventListener('submit', (e) => {
  e.preventDefault();
  const v = e.target.addr.value.trim();
  if (v) send('connect', {addr: v});
});

// ---------------------------------------------------------------- CONFIGURAÇÕES
const SECS = ['conta', 'jogo', 'voz', 'teclas', 'graficos', 'idioma', 'sobre'].map((k) => [k, 'sec_' + k]);
const LOCAL = JSON.parse(localStorage.getItem('multisix.ui') || '{}'); // preferências só da interface
function saveLocal() { localStorage.setItem('multisix.ui', JSON.stringify(LOCAL)); applyLocal(); }
function applyLocal() {
  document.documentElement.classList.toggle('still', !!LOCAL.reduce || qs.has('still'));
  document.querySelector('.grain').style.display = LOCAL.grain === false ? 'none' : '';
  document.querySelectorAll('.bg img').forEach((i) => { i.style.animationName = LOCAL.drift === false ? 'bgIn' : ''; });
}
applyLocal();
$('st-nav').insertAdjacentHTML('beforeend', SECS.map(([k, l], i) => `<li><button data-sec="${k}" style="--n:${i}"><i>${String(i + 1).padStart(2, '0')}</i><b data-i18n="${l}">${esc(t(l))}</b></button></li>`).join(''));
$('st-nav').addEventListener('click', (e) => { const b = e.target.closest('[data-sec]'); if (b) { U.sec = b.dataset.sec; render(); } });
const tog = (id, on, extra) => `<button class="toggle" role="switch" data-t="${id}" aria-checked="${!!on}"${extra || ''}></button>`;
const item = (n, title, text, ctl, cls) => `<div class="item${cls ? ' ' + cls : ''}" style="--n:${n}"><div><h4>${title}</h4>${text ? `<p>${text}</p>` : ''}</div><div class="ctl">${ctl}</div></div>`;
const range = (id, v, min, max, step, fmt) => `<div class="slider"><div class="range" data-r="${id}" data-min="${min}" data-max="${max}" data-step="${step}" style="--v:${((v - min) / (max - min)).toFixed(4)}"><i class="tr"></i><i class="fi"></i><i class="th"></i></div><span class="val num" data-rv="${id}">${fmt(v)}</span></div>`;
const FMT = {
  mic: (v) => `${Math.round(v * 100)}<small>%</small>`, out: (v) => `${Math.round(v * 100)}<small>%</small>`,
  vad: (v) => `${Math.round(v)}<small> dB</small>`,
};
const keycap = (id, vk, name, allowNone) => `<button class="keycap${vk ? '' : ' none'}" data-k="${id}" data-none="${allowNone ? 1 : 0}">${vk ? esc(name) : esc(t('k_none'))}</button>`;
function selBox(id, cur, list, def) {
  const items = [['', def]].concat(list.map((n) => [n, n]));
  const label = (items.find((x) => x[0] === cur) || items[0])[1];
  return `<div class="sel" data-s="${id}"><button type="button">${esc(label)}</button><ul>${items.map(([v, l]) => `<li><button type="button" data-v="${esc(v)}" aria-selected="${v === cur}">${esc(l)}</button></li>`).join('')}</ul></div>`;
}
function secHTML(k) {
  const v = (S && S.voice) || {};
  const H = (kick, title, lede) => `<p class="kicker">${esc(t(kick))}</p><h2>${esc(t(title))}</h2><p class="lede">${esc(t(lede))}</p>`;
  const e = (k, ...a) => esc(t(k, ...a));
  let n = 0;
  if (k === 'conta') return H('sec_conta', 'conta_title', 'conta_lede') + `<div class="st-items">
${item(n++, e('name_t'), S && S.player && !S.playerValid ? `<span class="warn">${e('name_bad')}</span>` : e('name_help'),
    `<input class="field" id="f-name" maxlength="20" value="${esc(S ? S.player : '')}" placeholder="${e('name_ph')}" spellcheck="false">`)}
${item(n++, e('chars_t'), S ? (S.chars ? e(S.chars === 1 ? 'chars_n1' : 'chars_n', S.chars) + (S.charName ? e('chars_sel', S.charName) : '') : e('chars_none')) : '', `<button class="btn" data-cmd="native" data-page="characters">${e('manage')}</button>`)}
${item(n++, e('discord_t'), e(S && !S.discordConfigured ? 'discord_off' : 'discord_on'), tog('showDiscord', S && S.showDiscord))}</div>`;
  if (k === 'jogo') return H('sec_jogo', 'jogo_title', 'jogo_lede') + `<div class="st-items">
${item(n++, e('gta_folder'), `${esc(S ? S.gameChip : '')}<div class="path">${esc((S && S.gamePath) || t('notset'))}</div>`, `<button class="btn" data-cmd="locate">${e('act_locate')}</button><button class="btn" data-cmd="verify">${e('act_verify')}</button>`)}
${item(n++, e('client_folder'), `${e('client_ver', (S && S.clientVersion) || '—')}${S && S.installSize ? ' · ' + esc(S.installSize) : ''}<div class="path">${esc((S && S.installDir) || '—')}</div>`, `<button class="btn" data-cmd="chdir">${e('change')}</button><button class="btn" data-cmd="opendir">${e('open')}</button>`)}
${item(n++, e('repair_t'), e('repair_text'), `<button class="btn gold" data-cmd="install"${S && S.busy ? ' disabled' : ''}>${e('act_repair')}</button>`)}</div>`;
  if (k === 'voz') return H('sec_voz', 'voz_title', 'voz_lede') + `<div class="st-items">
${item(n++, e('voz_title'), e('voz_toggle_text'), tog('v-enabled', v.enabled))}
${item(n++, e('mic_mode'), e(v.ptt ? 'ptt_text' : 'auto_text'), `<div class="seg" data-seg="ptt"><i class="knob"></i><button data-v="1" aria-pressed="${!!v.ptt}">${e('ptt')}</button><button data-v="0" aria-pressed="${!v.ptt}">${e('auto')}</button></div>`, v.enabled ? '' : 'dis')}
${item(n++, e('mic'), S && S.audioError ? esc(S.audioError) : e('mic_text'), selBox('input', v.input || '', (S && S.inputs) || [], t('win_default')), v.enabled ? '' : 'dis')}
${item(n++, e('out_t'), e('out_text'), selBox('output', v.output || '', (S && S.outputs) || [], t('win_default')), v.enabled ? '' : 'dis')}
${item(n++, e('mic_vol'), '', range('mic', v.mic == null ? 1 : v.mic, 0, 2, .01, FMT.mic), v.enabled ? '' : 'dis')}
${item(n++, e('out_vol'), '', range('out', v.out == null ? 1 : v.out, 0, 2, .01, FMT.out), v.enabled ? '' : 'dis')}
${item(n++, e('sens'), e('sens_text'), range('vad', v.vad == null ? -45 : v.vad, -70, -10, 1, FMT.vad), v.enabled && !v.ptt ? '' : 'dis')}</div>`;
  if (k === 'teclas') return H('sec_teclas', 'keys_title', 'keys_lede') + `<div class="st-items">
${item(n++, e('k_talk'), e('k_talk_text'), keycap('pttKey', v.pttKey, v.pttName, false))}
${item(n++, e('k_range'), e('k_range_text'), keycap('rangeKey', v.rangeKey, v.rangeName, true))}
${item(n++, e('k_mute'), e('k_mute_text'), keycap('muteKey', v.muteKey, v.muteName, true))}
${item(n++, e('k_start_range'), '', `<div class="seg" data-seg="range"><i class="knob"></i>${['r_whisper', 'r_normal', 'r_shout'].map((l, i) => `<button data-v="${i}" aria-pressed="${(v.range == null ? 1 : v.range) === i}">${e(l)}</button>`).join('')}</div>`)}</div>`;
  if (k === 'graficos') return H('sec_graficos', 'gfx_title', 'gfx_lede') + `<div class="st-items">
${item(n++, e('anim_t'), e('anim_text'), tog('l-anim', !LOCAL.reduce))}
${item(n++, e('drift_t'), e('drift_text'), tog('l-drift', LOCAL.drift !== false))}
${item(n++, e('grain_t'), e('grain_text'), tog('l-grain', LOCAL.grain !== false))}
${item(n++, e('chatwin_t'), e('chatwin_text'), tog('ini-chat_janela', S && S.ini && S.ini.chat_janela), S && S.ini && !S.ini.found ? 'dis' : '')}</div>`;
  if (k === 'idioma') return H('sec_idioma', 'sec_idioma', 'lang_lede') + `<div class="st-items" style="border:0;padding-top:8px"><div class="langs" style="animation:fadeUp .55s var(--ease) .12s both">
${L.LANGS.map(([c, name]) => `<button class="lang" data-lang="${c}" aria-pressed="${c === L.lang}"><b>${esc(name)}</b><span>${c === 'en' ? e('lang_default') : c === 'pt' ? 'Brasil' : 'France'}</span></button>`).join('')}</div></div>`;
  if (k === 'sobre') return H('sec_sobre', 'multiSIX', 'about_lede') + `<div class="st-items">
${item(n++, e('versions'), '', `<span class="about-big">Launcher<small>${esc(S ? S.launcherVersion : '')}</small></span><span class="about-big" style="margin-left:24px">${e('ver_client')}<small>${esc((S && S.clientVersion) || '—')}</small></span>`)}
${item(n++, e('srvlist_t'), e('srvlist_text'), `<button class="btn" data-cmd="refresh">${e('refresh')}</button>`)}
${item(n++, e('cfg_t'), e('cfg_text'), `<button class="btn" data-cmd="opencfg">${e('open')}</button>`)}
${item(n++, e('probe_t'), e('probe_text'), tog('ini-probe', S && S.ini && S.ini.probe), S && S.ini && !S.ini.found ? 'dis' : '')}
${item(n++, e('myserver_t'), e('myserver_text'), `<button class="btn" data-cmd="native" data-page="host">${e('open')}</button>`)}</div>`;
  return '';
}
let capturing = null, dragging = null;
function renderSettings() {
  const navBtns = [...$('st-nav').querySelectorAll('[data-sec]')];
  navBtns.forEach((b) => b.setAttribute('aria-current', b.dataset.sec === U.sec));
  const ix = SECS.findIndex((x) => x[0] === U.sec);
  const nb = navBtns[ix];
  if (nb) $('st-ind').style.transform = `translateY(${nb.parentElement.offsetTop}px)`;
  const s2 = S ? JSON.stringify([L.lang, S.player, S.playerValid, S.chars, S.charName, S.showDiscord, S.closeOnPlay, S.smoothStart, S.discordConfigured, S.gameChip, S.gamePath, S.installDir, S.clientVersion, S.busy, S.voice, S.inputs, S.outputs, S.audioError, S.ini, S.launcherVersion]) : '';
  if (U.sec !== sig.sec || (s2 !== sig.settings && !capturing && !dragging && !document.activeElement.matches('#st-body input') && !$('st-body').querySelector('.sel.open'))) {
    const changed = U.sec !== sig.sec;
    sig.sec = U.sec; sig.settings = s2;
    const body = $('st-body');
    body.innerHTML = `<section class="st-sec">${secHTML(U.sec)}</section>`;
    if (!changed) body.firstElementChild.style.animation = 'none', body.querySelectorAll('.item').forEach((x) => { x.style.animation = 'none'; });
    else body.scrollTop = 0;
    body.querySelectorAll('.seg').forEach(placeKnob);
    if (U.sec === 'voz' && S && !(S.inputs || []).length && !sig.devAsked) { sig.devAsked = true; send('devices'); }
  }
  $('st-ver').textContent = S ? t('st_ver', S.launcherVersion, S.clientVersion || '—') : '';
}
const body = $('st-body');
body.addEventListener('click', (e) => {
  const lg = e.target.closest('[data-lang]');
  if (lg) { setLang(lg.dataset.lang); return; }
  const tg = e.target.closest('[data-t]');
  if (tg) {
    const on = tg.getAttribute('aria-checked') !== 'true';
    tg.setAttribute('aria-checked', on);
    const id = tg.dataset.t;
    if (id === 'showDiscord' || id === 'closeOnPlay' || id === 'smoothStart') send('setBool', {key: id, value: on});
    else if (id === 'v-enabled') send('voice', {enabled: on});
    else if (id.startsWith('ini-')) send('ini', {key: id.slice(4), value: on});
    else if (id === 'l-anim') { LOCAL.reduce = !on; saveLocal(); }
    else if (id === 'l-drift') { LOCAL.drift = on; saveLocal(); }
    else if (id === 'l-grain') { LOCAL.grain = on; saveLocal(); }
    return;
  }
  const c = e.target.closest('[data-cmd]');
  if (c) { send(c.dataset.cmd, {page: c.dataset.page}); return; }
  const sg = e.target.closest('.seg[data-seg] [data-v]');
  if (sg) {
    const seg = sg.parentElement;
    seg.querySelectorAll('[data-v]').forEach((x) => x.setAttribute('aria-pressed', x === sg));
    placeKnob(seg);
    if (seg.dataset.seg === 'ptt') send('voice', {ptt: sg.dataset.v === '1'});
    if (seg.dataset.seg === 'range') send('voice', {range: +sg.dataset.v});
    return;
  }
  const sl = e.target.closest('.sel');
  if (sl) {
    const opt = e.target.closest('[data-v]');
    if (opt) {
      sl.classList.remove('open');
      sl.firstElementChild.textContent = opt.textContent;
      send('voice', {[sl.dataset.s]: opt.dataset.v});
    } else sl.classList.toggle('open');
    return;
  }
  const k = e.target.closest('[data-k]');
  if (k) startCapture(k);
});
document.addEventListener('mousedown', (e) => { if (!e.target.closest('.sel')) body.querySelectorAll('.sel.open').forEach((s) => s.classList.remove('open')); });
body.addEventListener('change', (e) => { if (e.target.id === 'f-name') send('player', {name: e.target.value.trim()}); });
body.addEventListener('keydown', (e) => { if (e.target.id === 'f-name' && e.key === 'Enter') e.target.blur(); });
// sliders
body.addEventListener('pointerdown', (e) => {
  const r = e.target.closest('.range'); if (!r) return;
  dragging = r; r.classList.add('drag'); r.setPointerCapture(e.pointerId); moveRange(e);
});
body.addEventListener('pointermove', (e) => { if (dragging) moveRange(e); });
body.addEventListener('pointerup', () => {
  if (!dragging) return;
  const r = dragging; dragging = null; r.classList.remove('drag');
  send('voice', {[r.dataset.r]: +r.dataset.val});
});
function moveRange(e) {
  const r = dragging, b = r.getBoundingClientRect();
  const min = +r.dataset.min, max = +r.dataset.max, step = +r.dataset.step;
  let v = min + clamp((e.clientX - b.left) / b.width, 0, 1) * (max - min);
  v = Math.round(v / step) * step;
  r.dataset.val = v;
  r.style.setProperty('--v', ((v - min) / (max - min)).toFixed(4));
  body.querySelector(`[data-rv="${r.dataset.r}"]`).innerHTML = FMT[r.dataset.r](v);
}
// captura de tecla (códigos virtuais do Windows: keyCode do navegador = VK)
const MOUSE_VK = {1: 4, 3: 5, 4: 6};
function startCapture(k) {
  if (capturing) capturing.classList.remove('wait');
  capturing = k; k.classList.add('wait'); k.textContent = t('k_press');
}
function finishCapture(vk) {
  const k = capturing; capturing = null;
  k.classList.remove('wait');
  if (vk !== null) send('voice', {[k.dataset.k]: vk});
  sig.settings = ''; render();
}
addEventListener('keydown', (e) => {
  if (!capturing) return;
  e.preventDefault(); e.stopImmediatePropagation();
  if (e.key === 'Escape') return finishCapture(null);
  if ((e.key === 'Backspace' || e.key === 'Delete') && capturing.dataset.none === '1') return finishCapture(0);
  finishCapture(e.keyCode);
}, true);
addEventListener('mousedown', (e) => {
  if (!capturing || e.target.closest('[data-k]') === capturing && e.button === 0) return;
  if (MOUSE_VK[e.button]) { e.preventDefault(); finishCapture(MOUSE_VK[e.button]); }
}, true);

// ---------------------------------------------------------------- CONECTANDO / ATUALIZANDO
let shownPct = 0, pctTarget = 0;
function tickPct() {
  shownPct += (pctTarget - shownPct) * .12;
  if (Math.abs(pctTarget - shownPct) < .3) shownPct = pctTarget;
  $('pct').textContent = Math.round(shownPct);
  if (shownPct !== pctTarget) requestAnimationFrame(tickPct);
}
function renderConnect() {
  if (!S) return;
  const L = S.launching;
  let steps, cur, p;
  if (L) {
    steps = [[t('step_game'), ''], [t('step_version'), ''], [t('step_open'), ''], [t('step_city'), '']];
    cur = clamp(S.launchStep - 1, 0, 3);
    p = [6, 30, 70, 92][cur];
    $('c-kicker').textContent = t('c_joining');
    $('c-name').textContent = S.launchTarget || '';
    $('c-file').textContent = S.launchKey || '—';
    $('c-rate').textContent = '—';
    $('c-eta').textContent = '—';
  } else {
    const ph = S.progPhase || 1;
    steps = [[t('up_gta'), ph === 1 ? S.progBytes : ''], [t('up_files'), ph === 2 ? S.progBytes : ''], [t('up_download'), ph === 3 ? S.progBytes : ''], [t('up_ready'), '']];
    cur = ph - 1;
    p = Math.round((S.prog || 0) * 100);
    $('c-kicker').textContent = t(ph === 1 ? 'c_checking' : 'c_updating');
    $('c-name').textContent = ph === 1 ? 'GTA VI' : 'multiSIX';
    $('c-file').textContent = S.progFile || '—';
    $('c-rate').textContent = S.progRate || '—';
    $('c-eta').textContent = S.progEta || '—';
  }
  const ss = JSON.stringify([L, steps.map((s) => s[0]), cur]);
  const ul = $('c-steps');
  if (ss !== sig.steps) {
    sig.steps = ss;
    ul.innerHTML = steps.map((s, i) => `<li class="${i < cur ? 'done' : i === cur ? 'now' : ''}" style="--n:${i}">${i < cur ? I.check : i === cur ? '<span class="spin" aria-hidden="true"></span>' : I.circle}${esc(s[0])}<em class="num"></em></li>`).join('');
  }
  steps.forEach((s, i) => { const em = ul.children[i] && ul.children[i].querySelector('em'); if (em) em.textContent = s[1] || ''; });
  $('c-bar').style.setProperty('--p', (p / 100).toFixed(4));
  if (p !== pctTarget) { pctTarget = p; requestAnimationFrame(tickPct); }
}
$('c-cancel').addEventListener('click', () => send('cancel'));

// ---------------------------------------------------------------- ENTRANDO NO SERVIDOR (caixinha por cima do launcher)
// O 6M.exe segura o launcher na tela até a janela do jogo existir e o cliente do 6M estar de pé; aí o jogo vem
// para a frente e o launcher fecha. Erro: aparece aqui mesmo, com Tentar de novo / Fechar.
const JOIN_STEPS = ['step_game', 'step_game', 'step_version', 'step_open', 'step_connect', 'step_enter'];
const JOIN_PCT = [4, 10, 22, 40, 72, 100];
let joinSig = '';
function joinOpen() { return !$('join').hidden; }
function renderJoin() {
  const box = $('join');
  const err = S && S.launchErr;
  const on = !!(S && (S.launching || err));
  box.hidden = !on;
  if (!on) { joinSig = ''; return; }
  const st = clamp(S.launchStep || 0, 0, 5);
  const sig = JSON.stringify([err || '', err ? -1 : st, S.launchTarget, L.lang]);
  if (sig === joinSig) return;
  joinSig = sig;
  box.firstElementChild.classList.toggle('err', !!err);
  $('j-kicker').textContent = t(err ? 'j_fail' : 'j_connecting');
  $('j-name').textContent = S.launchTarget || S.launchKey || '';
  $('j-step').textContent = err || t(JOIN_STEPS[st]) + '…';
  $('j-bar').style.setProperty('--p', ((err ? 100 : JOIN_PCT[st]) / 100).toFixed(3));
  $('j-acts').innerHTML = err
    ? `<button class="btn gold" data-j="retry">${esc(t('retry'))}</button><button class="btn" data-j="close">${esc(t('close'))}</button>`
    : `<button class="btn" data-j="cancel">${esc(t('cancel'))} <kbd>Esc</kbd></button>`;
}
$('join').addEventListener('click', (e) => {
  const b = e.target.closest('[data-j]'); if (!b) return;
  const k = b.dataset.j;
  if (k === 'cancel') send('cancel');
  if (k === 'close') send('dismissLaunch');
  if (k === 'retry') { const key = S && S.launchKey; send('dismissLaunch'); if (key) send('play', {key}); }
});

// ---------------------------------------------------------------- janelas: senha, primeira vez, erro, aviso
let modalKey = '';
function renderModal() {
  const v = $('veil');
  let key = '', html = '';
  if (S && S.wantPassword) {
    key = 'pw:' + S.pwTarget + L.lang;
    html = `<form class="sheet" id="m-pw"><p class="kicker">${esc(t('pw_kicker'))}</p><h2>${esc(t('x_password'))}</h2><p>${esc(t('pw_text', S.pwTarget))}</p>
<input class="field" type="password" name="pw" placeholder="${esc(t('pw_ph'))}" autocomplete="off"><div class="acts"><button class="btn gold">${esc(t('join_btn'))}</button><button type="button" class="btn" data-m="pwcancel">${esc(t('cancel'))}</button></div></form>`;
  } else if (S && S.wantFirstRun) {
    key = 'first' + L.lang;
    html = `<div class="sheet"><p class="kicker">${esc(t('first_kicker'))}</p><h2>${esc(t('first_title'))}</h2><p>${esc(t('first_text', S.gameExe || t('first_exe')))}</p>
<div class="acts"><button class="btn gold" data-m="locate">${esc(t('first_pick'))}</button><button class="btn" data-m="later">${esc(t('not_now'))}</button></div></div>`;
  } else if (S && S.error) {
    key = 'err:' + S.error + L.lang;
    const extra = S.st === 'gameMissing' ? `<button class="btn" data-m="locate2">${esc(t('locate_gta'))}</button>` : S.st === 'error' || S.st === 'gameInvalid' ? `<button class="btn" data-m="verify">${esc(t('retry'))}</button>` : '';
    html = `<div class="sheet err"><p class="kicker">${esc(t('err_kicker'))}</p><h2>${esc(t('err_title'))}</h2><p>${esc(S.error)}</p><div class="acts"><button class="btn gold" data-m="ok">${esc(t('ok'))}</button>${extra}</div></div>`;
  }
  if (key === modalKey) return;
  modalKey = key;
  v.hidden = !key;
  v.innerHTML = html;
  const f = v.querySelector('input'); if (f) setTimeout(() => f.focus(), 50);
}
$('veil').addEventListener('click', (e) => {
  const b = e.target.closest('[data-m]'); if (!b) return;
  const m = b.dataset.m;
  if (m === 'pwcancel') send('password', {pw: ''});
  if (m === 'locate') send('firstRunDone', {locate: true});
  if (m === 'later') send('firstRunDone', {locate: false});
  if (m === 'ok') send('dismissError');
  if (m === 'locate2') { send('dismissError'); send('locate'); }
  if (m === 'verify') { send('dismissError'); send('verify'); }
  modalKey = '!'; $('veil').hidden = true;
});
$('veil').addEventListener('submit', (e) => {
  e.preventDefault();
  const pw = e.target.pw.value;
  if (pw) { send('password', {pw}); modalKey = '!'; $('veil').hidden = true; }
});
let toastTxt = '';
function renderToast() {
  const t = (S && S.toast) || '';
  if (t === toastTxt) return;
  toastTxt = t;
  const el = $('toast');
  el.hidden = !t;
  if (t) { el.textContent = t; retrigger(el, 'toast'); }
}

// ---------------------------------------------------------------- topo: conta e busca
function renderTop() {
  const n = (S && S.player) || '';
  $('uname').textContent = n || t('top_setname');
  $('av').textContent = n ? n[0].toUpperCase() : '?';
  $('ustate').textContent = !S ? '' : t(S.gameOk === 2 ? 'top_gamebad' : n ? 'top_online' : 'top_noname');
}
const q = $('q');
q.addEventListener('input', () => { U.q = q.value; if (U.page !== 'servers') go('servers', {tab: 'all'}); else { sig.list = ''; render(); } });
q.addEventListener('keydown', (e) => { if (e.key === 'Escape') { q.value = ''; U.q = ''; q.blur(); render(); } });

// ---------------------------------------------------------------- idioma (en padrão, pt, fr): seletor no topo e em Configurações > Idioma
const langBtn = $('lang-cur'), langList = $('lang-list'), langPick = $('langpick');
function renderLangPick() {
  const cur = L.LANGS.find((x) => x[0] === L.lang) || L.LANGS[0];
  if (langBtn && cur) langBtn.textContent = cur[2];
  if (langList) langList.innerHTML = L.LANGS.map(([c, name, short]) => `<li><button type="button" role="menuitemradio" data-lang="${c}" aria-checked="${c === L.lang}"><b>${short}</b>${esc(name)}</button></li>`).join('');
}
function applyLang(c) { // troca os textos da página (sem avisar o 6M.exe)
  L.set(c);
  renderLangPick();
  renderNews();
  for (const k in sig) sig[k] = '';
  sig.hero = sig.hero ? '#' : '';
  modalKey = '!';
  joinSig = '';
  render();
}
function setLang(c) { // escolha do jogador: a página muda na hora e o 6M.exe grava (launcher + sixm.ini do jogo)
  applyLang(c);
  send('lang', {code: L.lang});
}
if (langBtn) {
  langBtn.addEventListener('click', (e) => { e.stopPropagation(); const open = !langPick.classList.contains('open'); langPick.classList.toggle('open', open); langBtn.setAttribute('aria-expanded', open); });
  langList.addEventListener('click', (e) => { const b = e.target.closest('[data-lang]'); if (b) { setLang(b.dataset.lang); langPick.classList.remove('open'); langBtn.setAttribute('aria-expanded', false); } });
  document.addEventListener('mousedown', (e) => { if (!e.target.closest('#langpick')) { langPick.classList.remove('open'); langBtn.setAttribute('aria-expanded', false); } });
}
renderLangPick();

// ---------------------------------------------------------------- teclado
function moveSel(d) {
  const rows = U.page === 'servers' ? listRows() : homeRows();
  if (!rows.length) return;
  const f = U.page === 'servers' ? (rows.find((r) => r.key === (U.sel || (S && S.selKey))) || rows[0]) : featured(rows);
  const i = clamp(rows.findIndex((r) => f && r.key === f.key) + d, 0, rows.length - 1);
  if (U.page === 'home') $('tiles').classList.add('flip');
  select(rows[i].key);
  const el = $('sv-list').querySelector('[aria-current=true]'); if (el) el.scrollIntoView({block: 'nearest', behavior: 'smooth'});
}
addEventListener('keydown', (e) => {
  if (capturing) return;
  const typing = e.target.matches('input,textarea');
  if (e.ctrlKey && (e.key === 'k' || e.key === 'K')) { e.preventDefault(); q.focus(); q.select(); return; }
  if (joinOpen()) {
    if (e.key === 'Escape') { e.preventDefault(); send(S && S.launchErr ? 'dismissLaunch' : 'cancel'); }
    else if (e.key === 'Enter' && S && S.launchErr) { e.preventDefault(); const r = $('join').querySelector('[data-j=retry]'); if (r) r.click(); }
    return;
  }
  if (e.key === 'Escape') {
    if (langPick && langPick.classList.contains('open')) { langPick.classList.remove('open'); return; }
    if (!$('veil').hidden) { const c = $('veil').querySelector('[data-m=pwcancel],[data-m=later],[data-m=ok]'); if (c) c.click(); return; }
    if (U.page === 'connect') { send('cancel'); return; }
    if (typing) return;
    if (U.page !== 'home') go('home');
    return;
  }
  if (typing || !$('veil').hidden) return;
  const k = e.key.toLowerCase();
  if (U.page === 'home' || U.page === 'servers') {
    if (e.key === 'Enter') { const f = U.page === 'servers' ? (listRows().find((r) => r.key === (U.sel || (S && S.selKey))) || listRows()[0]) : featured(homeRows()); if (f) doPlay(f.key); e.preventDefault(); }
    else if (k === 'f') { const f = featured(homeRows()); if (f) toggleFav(U.sel || f.key); }
    else if (k === 'a' || e.key === 'ArrowLeft' || (U.page === 'servers' && (k === 'w' || e.key === 'ArrowUp'))) { e.preventDefault(); moveSel(-1); }
    else if (k === 'd' || e.key === 'ArrowRight' || (U.page === 'servers' && (k === 's' || e.key === 'ArrowDown'))) { e.preventDefault(); moveSel(1); }
    else if (e.key === 'Tab' && U.page === 'home') {
      e.preventDefault();
      const i = CHIPS_HOME.findIndex((c) => c[0] === U.filter);
      U.filter = CHIPS_HOME[(i + (e.shiftKey ? CHIPS_HOME.length - 1 : 1)) % CHIPS_HOME.length][0];
      sig.tiles = ''; $('tiles').classList.add('flip'); render();
    }
  } else if (U.page === 'settings' && (k === 'w' || k === 's' || e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
    e.preventDefault();
    const i = SECS.findIndex((x) => x[0] === U.sec) + (k === 'w' || e.key === 'ArrowUp' ? -1 : 1);
    U.sec = SECS[clamp(i, 0, SECS.length - 1)][0]; render();
  }
});

// ---------------------------------------------------------------- render geral
function render() {
  renderTop();
  if (S) { // fundo: servidor em destaque (ou o que está abrindo)
    const lt = S.launching && baseRows().find((r) => r.key === S.launchKey);
    const f = lt || featured(U.page === 'servers' ? listRows() : homeRows());
    setBg(f ? imgOf(f) : 'costa');
  }
  if (U.page === 'home') renderHome();
  if (U.page === 'servers') renderServers();
  if (U.page === 'settings') renderSettings();
  if (U.page === 'connect') renderConnect();
  renderJoin();
  renderModal();
  renderToast();
}
function onState(st) {
  const firstState = !S;
  S = st;
  conRender(st.con);
  if (S.lang && S.lang !== L.lang) applyLang(S.lang);
  if (firstState && !U.sel) U.sel = S.selKey || S.homeKey || '';
  if (U.sel && !baseRows().some((r) => r.key === U.sel)) U.sel = S.homeKey || '';
  // telas de progresso: verificação/instalação/abertura do jogo (depois da abertura)
  // a entrada num servidor NÃO troca de tela: aparece a caixinha "Conectando" por cima (renderJoin)
  const working = S.busy && !S.launching && splashGone;
  if (working && U.page !== 'connect') go('connect');
  else if (!working && U.page === 'connect') go(U.prevPage === 'connect' ? 'home' : U.prevPage);
  if (S.goto) {
    const [p, sec] = S.goto.split(':');
    go(p, {sec: sec || U.sec});
    if (S.focusName) setTimeout(() => { const f = $('f-name'); if (f) f.focus(); }, 400);
    send('gotoDone');
  }
  render();
  feedSplash();
}
window.__multisix = {state: onState, go, U}; // usado pelo teste (render headless)

// ---------------------------------------------------------------- abertura: splash aprovado com o progresso real da verificação
let splashGone = false, splashT0 = performance.now();
function bootProgress() {
  if (!S) return .04;
  if (S.st === 'loading') return .2;
  if (S.busy && S.progPhase === 1) return .2 + .75 * (S.prog || 0);
  if (S.busy) return .95;
  return 1;
}
function feedSplash() {
  if (splashGone) return;
  const fr = $('splash-frame');
  const sp = fr && fr.contentWindow && fr.contentWindow.__splash;
  if (!sp || !sp.set) return;
  sp.onDone = endSplash;
  sp.set(bootProgress());
}
function endSplash() {
  if (splashGone) return;
  splashGone = true;
  $('splash').classList.add('out');
  document.body.classList.remove('boot');
  setTimeout(() => { $('splash').remove(); }, 1000);
  setTimeout(() => $('tiles').classList.add('settled'), 2800);
  if (S && S.busy && !S.launching) go('connect');
}
if (qs.has('nosplash')) { $('splash').remove(); splashGone = true; document.body.classList.remove('boot'); setTimeout(() => $('tiles').classList.add('settled'), 2800); }
else {
  // o 6M-Setup já mostrou o splash até o fim: começa do último quadro dele (cheio) e só faz o fade para o início
  if (qs.has('handoff')) $('splash-frame').src = 'splash.html?full';
  $('splash-frame').addEventListener('load', feedSplash);
  $('splash-frame').addEventListener('error', endSplash);
  setInterval(feedSplash, 250);
  setTimeout(() => { if (!S) { const fr = $('splash-frame'); const sp = fr.contentWindow && fr.contentWindow.__splash; if (sp && sp.set) sp.set(1); else endSplash(); } }, 15000);
  setTimeout(endSplash, 60000); // nunca prende o jogador na abertura
}

// ---------------------------------------------------------------- console F8 (o texto e os comandos vivem no 6M.exe)
const conEl = $('con'), conLog = $('con-log'), conIn = $('con-in');
let conN = -1;
const conHist = []; let conPos = -1;
function conToggle(on) {
  const open = on === undefined ? conEl.hidden : on;
  conEl.hidden = !open;
  if (open) { conIn.value = ''; conPos = -1; setTimeout(() => conIn.focus(), 0); conLog.scrollTop = conLog.scrollHeight; }
}
function conRender(c) {
  if (!c || c.n === conN) return;
  conN = c.n;
  conLog.textContent = '';
  (c.lines || []).forEach((l) => { const d = document.createElement('div'); if (l[0]) d.className = l[0]; d.textContent = l[1]; conLog.appendChild(d); });
  conLog.scrollTop = conLog.scrollHeight;
}
$('con-open').addEventListener('click', () => conToggle());
$('con-x').addEventListener('click', () => conToggle(false));
$('con-open').addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); conToggle(); } });
addEventListener('keydown', (e) => {
  if (e.key === 'F8') { e.preventDefault(); conToggle(); }
  else if (e.key === 'Escape' && !conEl.hidden) { e.preventDefault(); e.stopPropagation(); conToggle(false); }
}, true);
conIn.addEventListener('keydown', (e) => {
  e.stopPropagation(); // as teclas do console não viram atalhos do launcher
  if (e.key === 'Enter') {
    const line = conIn.value.trim();
    conIn.value = '';
    if (line) { if (conHist[conHist.length - 1] !== line) conHist.push(line); conPos = -1; send('console', {line}); }
  } else if (e.key === 'ArrowUp' || e.key === 'ArrowDown') {
    e.preventDefault();
    if (!conHist.length) return;
    conPos = e.key === 'ArrowUp' ? (conPos < 0 ? conHist.length - 1 : Math.max(0, conPos - 1)) : (conPos < 0 ? -1 : conPos + 1);
    conIn.value = conPos >= 0 && conPos < conHist.length ? conHist[conPos] : '';
    if (conPos >= conHist.length) conPos = -1;
  }
});

// ---------------------------------------------------------------- ligação com o 6M.exe
if (wv) {
  wv.addEventListener('message', (e) => { if (e.data && e.data.type === 'state') onState(e.data); });
  send('hello');
} else if (window.MOCK) window.MOCK.start(onState);
if (qs.get('page')) go(qs.get('page'), {sec: qs.get('sec') || undefined, tab: qs.get('tab') || undefined});
})();
