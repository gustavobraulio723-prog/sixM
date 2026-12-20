// SÓ PARA TESTE (render headless fora do 6M.exe): estado falso com os dados do mockup aprovado.
// O build-mingw.sh apaga este arquivo da pasta ui do launcher; no 6M.exe o estado vem do C++.
(() => {
if (window.chrome && window.chrome.webview) return;
const qs = new URLSearchParams(location.search);
const R = (name, img, players, max, ms, tags, desc, fav, names) => ({key: img + '.multisix.gg:30120', name, img, players, max, ms, online: 1, tags, desc: desc || '', fav: !!fav, password: false, version: '0.7.2', names: names || []});
const rows = [
  R('Costa Dourada', 'costa', 47, 64, 24, ['Roleplay', 'Whitelist'], 'Roleplay sério no litoral de Leonida. Economia viva, facções, polícia com hierarquia e whitelist aberta.', true, ['Rafa_Moreira', 'Duda', 'Kaio.Silva', 'Lena', 'Biel_RJ', 'Tchelo', 'Marina', 'Juan', 'Zé Pequeno', 'Nanda']),
  R('Morro do Sol', 'morro', 61, 64, 31, ['Roleplay', 'Facções'], 'Favela, morro e asfalto. Facções organizadas e eventos toda noite.'),
  R('Zona Leste Drift', 'drift', 29, 48, 18, ['Corrida', 'Drift'], 'Corridas, drift e encontros no porto. Garagem própria e ranking semanal.'),
  R('Baixada Vice', 'baixada', 38, 64, 46, ['Roleplay', 'Vida real'], 'Roleplay de vida real na baixada de Vice City.', true),
  R('Leonida Livre', 'livre', 12, 32, 27, ['Freeroam'], 'Mundo aberto sem regras de roleplay. Entre e faça o que quiser.'),
  R('Capital Federal', 'capital', 22, 64, 58, ['Roleplay', 'Política'], ''),
  R('Porto Seguro PVP', 'porto', 16, 32, 39, ['PVP', 'Arena'], 'Arenas e guerras de território.'),
  R('Trilhas 4x4', 'trilhas', 6, 24, 72, ['Freeroam', 'Off-road'], ''),
  R('Distrito 9 RP', 'distrito', 0, 48, -1, ['Roleplay'], ''),
];
rows[8].online = 0;
const state = {
  type: 'state', seq: 1, st: 'ready', status: 'Tudo pronto. Escolha um servidor e jogue.', error: '', busy: false, launching: false, launchStep: 0,
  launchTarget: 'Costa Dourada', launchKey: 'costa.multisix.gg:30120', prog: 0.62, progLabel: 'Baixando cliente', progPhase: 3,
  progFile: 'veiculos/pack_nacionais_03.rpf', progRate: '18,4 MB/s', progEta: '14 segundos', progBytes: '412 de 664 MB',
  action: {kind: 4, label: 'Jogar agora', hint: '', enabled: true}, installSize: '664 MB',
  player: 'Ian', playerValid: true, gameOk: 1, gameChip: 'GTA VI verificado', gameLine: '', gamePath: 'C:\\Program Files\\Rockstar Games\\Grand Theft Auto VI',
  installDir: 'C:\\Users\\voce\\AppData\\Local\\VODKA', closeOnPlay: false, showDiscord: true, discordConfigured: false,
  launcherVersion: '1.0.0', clientVersion: '2026.12.17', lastServer: '', selKey: rows[0].key, homeKey: rows[0].key, history: [rows[2].key, rows[0].key],
  rows,
  voice: {enabled: true, ptt: true, pttKey: 66, rangeKey: 122, muteKey: 0, pttName: 'B', rangeName: 'F11', muteName: '', input: '', output: '', mic: 1, out: 0.85, vad: -45, range: 1},
  inputs: ['Microfone (Realtek Audio)', 'Headset HyperX'], outputs: ['Alto-falantes (Realtek Audio)', 'Headset HyperX'], audioError: '',
  ini: {found: true, chat_janela: false, probe: false}, chars: 2, charName: 'Rafa Moreira', wantFirstRun: false, gameExe: 'GTA6.exe',
  wantPassword: false, pwTarget: '', toast: '', goto: '', focusName: false,
};
if (qs.get('mock') === 'connect') { state.launching = true; state.launchStep = 3; }
if (qs.get('mock') === 'joinerr') state.launchErr = 'O GTA VI não abriu em 3 minutos. Confira se o VODKA abre sozinho e tente de novo.';
if (qs.get('mock') === 'update') { state.busy = true; state.st = 'busy'; }
if (qs.get('mock') === 'error') state.error = 'Não foi possível baixar a lista de arquivos do cliente (sem internet?).\nConfira sua conexão e tente de novo.';
if (qs.get('mock') === 'first') state.wantFirstRun = true;
if (qs.get('mock') === 'password') { state.wantPassword = true; state.pwTarget = 'Costa Dourada'; }
window.MOCK_NEWS = [
  {label: '17 dez', title: 'Atualização 0.7.2', text: 'Sincronização de veículos mais estável e menos quedas ao entrar.'},
  {label: 'Sáb', title: 'Corrida no porto, 21h', text: 'Evento aberto no Zona Leste Drift, com 48 vagas.'},
];
window.MOCK = {
  start(cb) { this.cb = cb; setTimeout(() => cb(JSON.parse(JSON.stringify(state))), qs.has('nosplash') ? 0 : 1200); },
  cmd(m) {
    if (m.cmd === 'fav') { const r = state.rows.find((x) => x.key === m.key); if (r) r.fav = !r.fav; }
    if (m.cmd === 'select') state.selKey = m.key;
    if (m.cmd === 'console') { const c = state.con || (state.con = {n: 1, lines: [['pink', '6M — console (F8). Digite help.']]}); c.lines.push(['cyan', '> ' + m.line]); c.lines.push(['', 'status: Tudo pronto.']); c.n++; }
    if (m.cmd === 'dismissError') state.error = '';
    this.cb && this.cb(JSON.parse(JSON.stringify(state)));
  },
};
})();
