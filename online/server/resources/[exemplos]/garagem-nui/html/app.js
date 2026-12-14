// Página da NUI: recebe mensagens do Lua (SendNUIMessage) e chama callbacks (RegisterNUICallback) com fetch.
const $ = (s) => document.querySelector(s);
const nui = (nome, dados = {}) =>
  fetch(`https://${GetParentResourceName()}/${nome}`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(dados) })
    .then((r) => r.json()).catch(() => null);

let carros = [], categoria = 'Todos', sel = 0;

const desenho = (cor) => `
  <svg viewBox="0 0 200 74"><defs><linearGradient id="g${cor.slice(1)}" x1="0" x2="1"><stop offset="0" stop-color="${cor}"/><stop offset="1" stop-color="#ffffff" stop-opacity=".85"/></linearGradient></defs>
  <path d="M14 50 Q16 36 40 33 L66 20 Q80 13 104 13 L132 14 Q150 16 166 32 L184 36 Q194 39 194 50 L194 54 Q194 58 188 58 L14 58 Q8 58 9 54 Z" fill="url(#g${cor.slice(1)})"/>
  <path d="M72 24 Q84 18 102 18 L128 19 Q142 21 154 33 L70 33 Z" fill="#12061f" opacity=".75"/>
  <circle cx="52" cy="58" r="13" fill="#12061f"/><circle cx="52" cy="58" r="6" fill="#bbb"/>
  <circle cx="156" cy="58" r="13" fill="#12061f"/><circle cx="156" cy="58" r="6" fill="#bbb"/>
  <rect x="0" y="68" width="200" height="3" rx="1.5" fill="${cor}" opacity=".35"/></svg>`;

function visiveis() {
  const q = $('#busca').value.trim().toLowerCase();
  return carros.filter((c) => (categoria === 'Todos' || c.categoria === categoria) && (!q || (c.nome + ' ' + c.modelo).toLowerCase().includes(q)));
}

function render() {
  const cats = ['Todos', ...new Set(carros.map((c) => c.categoria))];
  $('#cats').innerHTML = cats.map((c) => `<button class="cat ${c === categoria ? 'on' : ''}" data-c="${c}">${c}</button>`).join('');
  const lista = visiveis();
  sel = Math.min(sel, Math.max(lista.length - 1, 0));
  $('#lista').innerHTML = lista.map((c, i) => `
    <div class="carro ${i === sel ? 'sel' : ''}" style="--c:${c.cor}" data-m="${c.modelo}">
      ${desenho(c.cor)}<h3>${c.nome}</h3><div class="tag">${c.categoria} · ${c.modelo}</div><div class="pegar">Pegar</div>
    </div>`).join('') || '<p style="color:#8d83a8">Nenhum carro com esse nome.</p>';
}

window.addEventListener('message', (e) => {
  const m = e.data || {};
  if (m.action === 'abrir') {
    carros = m.carros || [];
    $('#ola').textContent = `Olá, ${m.jogador || 'jogador'} — escolha um carro`;
    $('#menu').classList.remove('hidden');
    $('#busca').value = '';
    render();
    setTimeout(() => $('#busca').focus(), 50);
  } else if (m.action === 'fechar') {
    $('#menu').classList.add('hidden');
  } else if (m.action === 'hud') {
    $('#hud-info').textContent = `X ${Math.round(m.x)} · Y ${Math.round(m.y)} · ${m.perto} no raio · ${m.carros} carros`;
  }
});

$('#cats').addEventListener('click', (e) => { if (e.target.dataset.c) { categoria = e.target.dataset.c; sel = 0; render(); } });
$('#busca').addEventListener('input', () => { sel = 0; render(); });
$('#lista').addEventListener('click', (e) => { const el = e.target.closest('.carro'); if (el) nui('spawn', { modelo: el.dataset.m }); });
$('#fechar').addEventListener('click', () => nui('fechar'));
document.addEventListener('keydown', (e) => {
  if ($('#menu').classList.contains('hidden')) return;
  const lista = visiveis();
  if (e.key === 'Escape') nui('fechar');
  else if (e.key === 'Enter' && lista[sel]) nui('spawn', { modelo: lista[sel].modelo });
  else if (e.key === 'ArrowRight' || e.key === 'ArrowDown') { sel = Math.min(sel + 1, lista.length - 1); render(); }
  else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') { sel = Math.max(sel - 1, 0); render(); }
});
