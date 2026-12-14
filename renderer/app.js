'use strict';
const $ = (id) => document.getElementById(id);
const el = {
  title: $('title'), statusText: $('statusText'), mainBtn: $('mainBtn'), cancelBtn: $('cancelBtn'),
  progressBox: $('progressBox'), fill: $('fill'), pDetail: $('pDetail'), pSpeed: $('pSpeed'),
  errorBox: $('errorBox'), player: $('player'), installDir: $('installDir'), chooseBtn: $('chooseBtn'),
  openBtn: $('openBtn'), repairBtn: $('repairBtn'), serverChip: $('serverChip'), serverText: $('serverText'),
  versionChip: $('versionChip'),
};

let state = 'loading'; // loading | not_installed | update | repair | ready | busy | error
let info = null;
let playerTimer = null;

const fmtBytes = (n) => {
  if (n >= 1073741824) return (n / 1073741824).toFixed(2) + ' GB';
  if (n >= 1048576) return (n / 1048576).toFixed(1) + ' MB';
  if (n >= 1024) return (n / 1024).toFixed(0) + ' KB';
  return n + ' B';
};

function showError(msg) {
  el.errorBox.textContent = msg || '';
  el.errorBox.hidden = !msg;
}

function render() {
  const labels = {
    loading: ['Verificando atualizações…', 'Aguarde…', true],
    error: ['Não foi possível verificar o jogo.', 'Tentar novamente', false],
    not_installed: ['Pronto para instalar.', 'Instalar', false],
    update: ['Atualização disponível.', 'Atualizar', false],
    repair: ['Arquivos faltando ou alterados.', 'Reparar', false],
    ready: ['Tudo pronto. Entre no modo online.', 'Jogar online', false],
    busy: ['', 'Baixando…', true],
  };
  const [status, btn, disabled] = labels[state];
  if (state !== 'busy') el.statusText.textContent = status;
  el.mainBtn.textContent = btn;
  el.mainBtn.disabled = disabled;
  el.cancelBtn.hidden = state !== 'busy';
  el.progressBox.hidden = state !== 'busy';
  el.repairBtn.hidden = !(state === 'ready' || state === 'repair');
  el.chooseBtn.disabled = state === 'busy';
}

async function check() {
  state = 'loading';
  showError('');
  render();
  const r = await window.api.check();
  if (!r.ok) {
    state = 'error';
    render();
    showError(r.error);
    return;
  }
  info = r;
  el.versionChip.textContent = 'v' + r.version;
  state = r.status;
  render();
  if (state === 'not_installed' || state === 'update') {
    el.statusText.textContent = `${state === 'update' ? 'Atualização disponível' : 'Pronto para instalar'} · ${fmtBytes(r.totalBytes)}`;
  }
}

async function runInstall() {
  showError('');
  state = 'busy';
  el.fill.style.width = '0%';
  el.pDetail.textContent = 'Preparando…';
  el.pSpeed.textContent = '';
  el.statusText.textContent = 'Instalando…';
  render();
  const r = await window.api.install();
  if (r.ok) {
    await check();
  } else if (r.cancelled) {
    await check();
    el.statusText.textContent = 'Pausado. O download continua de onde parou.';
  } else {
    await check();
    showError(r.error || 'Falha na instalação');
  }
}

async function play() {
  showError('');
  el.mainBtn.disabled = true;
  const r = await window.api.play();
  el.mainBtn.disabled = false;
  if (!r.ok) {
    showError(r.error);
    return;
  }
  el.statusText.textContent = 'Jogo iniciado. Conectando ao servidor online…';
}

el.mainBtn.addEventListener('click', () => {
  if (state === 'ready') return play();
  if (state === 'error') return check();
  if (['not_installed', 'update', 'repair'].includes(state)) return runInstall();
});
el.cancelBtn.addEventListener('click', () => window.api.cancel());
el.repairBtn.addEventListener('click', runInstall);
el.openBtn.addEventListener('click', () => window.api.openDir());
el.chooseBtn.addEventListener('click', async () => {
  const s = await window.api.chooseDir();
  if (s) {
    el.installDir.value = s.installDir;
    check();
  }
});
el.player.addEventListener('input', () => {
  clearTimeout(playerTimer);
  playerTimer = setTimeout(() => window.api.saveSettings({ player: el.player.value }), 300);
});

window.api.onProgress((p) => {
  if (state !== 'busy') return;
  if (p.phase === 'verifying') {
    el.statusText.textContent = 'Verificando arquivos…';
    el.fill.style.width = ((p.fileIndex / p.fileCount) * 100).toFixed(1) + '%';
    el.pDetail.textContent = `${p.fileIndex}/${p.fileCount} · ${p.file}`;
    el.pSpeed.textContent = '';
  } else if (p.phase === 'downloading') {
    el.statusText.textContent = 'Baixando…';
    const pct = p.total ? (p.done / p.total) * 100 : 0;
    el.fill.style.width = pct.toFixed(1) + '%';
    el.pDetail.textContent = `${fmtBytes(p.done)} / ${fmtBytes(p.total)} · arquivo ${p.fileIndex}/${p.fileCount}`;
    const eta = p.speed > 0 ? Math.round((p.total - p.done) / p.speed) : 0;
    el.pSpeed.textContent = `${fmtBytes(p.speed)}/s${eta ? ' · ' + Math.floor(eta / 60) + 'm ' + (eta % 60) + 's' : ''}`;
  }
});

async function pollServer() {
  const r = await window.api.ping();
  el.serverChip.classList.toggle('online', r.online);
  el.serverChip.classList.toggle('offline', !r.online);
  el.serverText.textContent = r.online ? `Servidor online · ${r.ms} ms` : 'Servidor offline';
}

(async function boot() {
  const init = await window.api.init();
  document.title = init.name;
  el.player.value = init.settings.player || '';
  el.installDir.value = init.settings.installDir;
  render();
  pollServer();
  setInterval(pollServer, 15000);
  check();
})();
