// rp-base: telas. Recebe {tipo, dados} do client/main.lua e responde com fetch para os RegisterNUICallback.
const $ = (s, r = document) => r.querySelector(s);
const recurso = typeof GetParentResourceName === 'function' ? GetParentResourceName() : 'rp-base';
const enviar = (nome, dados = {}) =>
  fetch(`https://${recurso}/${nome}`, { method: 'POST', body: JSON.stringify(dados) }).catch(() => {});
const dinheiro = (v) => '$ ' + Math.floor(Number(v) || 0).toLocaleString('pt-BR');
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const mostrar = (el, sim) => el.classList.toggle('oculto', !sim);

// ---------- HUD ----------
function hud(d) {
  mostrar($('#hud'), true);
  const pct = { vida: (d.vida / (d.vidaMax || 200)) * 100, colete: d.colete, fome: d.fome, sede: d.sede };
  for (const [k, v] of Object.entries(pct)) {
    const el = $(`.barra[data-k="${k}"]`);
    const n = Math.max(0, Math.min(100, Math.round(v || 0)));
    $('.val', el).textContent = n;
    $('b', el).style.width = n + '%';
    el.classList.toggle('baixo', k !== 'colete' && n <= 20);
  }
  $('#hud-hora').textContent = d.hora || '--:--';
  $('#hud-carteira').textContent = dinheiro(d.carteira);
  $('#hud-banco').textContent = dinheiro(d.banco);
  $('#hud-voz').classList.toggle('ativa', !!d.falando);
  $('#hud-id').textContent = `ID ${d.id} · Passaporte ${d.personagem}`;
}

// ---------- notificações ----------
const titulos = { sucesso: 'Feito', erro: 'Não deu', aviso: 'Atenção', info: 'Aviso' };
function nota(d) {
  const el = document.createElement('div');
  el.className = 'nota ' + (d.tipo || 'info');
  el.innerHTML = `<small class="rot">${titulos[d.tipo] || 'Aviso'}</small>${esc(d.texto)}`;
  const lista = $('#notas');
  lista.prepend(el);
  while (lista.children.length > 5) lista.lastChild.remove();
  setTimeout(() => { el.classList.add('sai'); setTimeout(() => el.remove(), 450); }, 4500);
}

let anuncioTimer;
function anuncio(d) {
  const el = $('#anuncio');
  mostrar(el, false); void el.offsetWidth; // reinicia a animação
  $('p', el).textContent = d.texto;
  $('em', el).textContent = '— ' + (d.por || 'Servidor');
  mostrar(el, true);
  clearTimeout(anuncioTimer);
  anuncioTimer = setTimeout(() => mostrar(el, false), 9000);
}

function dica(d) {
  const el = $('#dica');
  if (!d) return mostrar(el, false);
  $('kbd', el).textContent = d.tecla;
  $('span', el).textContent = d.texto;
  mostrar(el, true);
}

// ---------- personagens ----------
let sexo = 'M';
function personagens(d) {
  mostrar($('#personagens'), true);
  const lista = $('#pers-lista');
  lista.innerHTML = '';
  (d.lista || []).forEach((p, i) => {
    const li = document.createElement('li');
    li.style.animationDelay = i * 70 + 'ms';
    const grupos = (p.grupos || []).length ? ' · ' + p.grupos.map(esc).join(', ') : '';
    li.innerHTML = `<div><div class="nome">${esc(p.nome)} ${esc(p.sobrenome)}</div>
      <div class="meta">${p.idade} anos · ${p.sexo === 'F' ? 'Feminino' : 'Masculino'} · ${dinheiro(p.dinheiro)}${grupos}</div></div>
      <span class="entrar">Entrar →</span>`;
    li.tabIndex = 0;
    li.onclick = () => enviar('escolher', { id: p.id });
    lista.appendChild(li);
  });
  const n = (d.lista || []).length;
  mostrar($('#pers-vazio'), n === 0);
  $('#pers-cont').textContent = `${n} de ${d.max}`;
  $('#pers-form').classList.toggle('cheio', n >= d.max);
  $('#pers-erro').textContent = d.erro || (n >= d.max ? 'Você chegou no limite de personagens.' : '');
  // dá para fazer tudo pelo teclado: já começa no primeiro campo (ou no primeiro personagem)
  setTimeout(() => {
    const alvo = n >= d.max ? lista.querySelector('li') : (d.erro ? null : $('#pers-form input[name="nome"]'));
    if (alvo && !document.activeElement?.matches('#pers-form input')) alvo.focus();
  }, 60);
}
document.querySelectorAll('.sexo button').forEach((b) => b.onclick = () => {
  sexo = b.dataset.sexo;
  document.querySelectorAll('.sexo button').forEach((x) => x.classList.toggle('ativo', x === b));
});
$('#pers-form').onsubmit = (e) => {
  e.preventDefault();
  const f = new FormData(e.target);
  $('#pers-erro').textContent = '';
  enviar('criar', { nome: f.get('nome'), sobrenome: f.get('sobrenome'), idade: Number(f.get('idade')), sexo });
};

// ---------- inventário ----------
let inv = null, invSel = null;
function inventario(d) {
  inv = d;
  mostrar($('#inventario'), true);
  $('#inv-peso').textContent = `${d.peso.toLocaleString('pt-BR')} / ${d.max} kg`;
  $('#inv-peso-barra').style.width = Math.min(100, (d.peso / d.max) * 100) + '%';
  const lista = $('#inv-lista');
  lista.innerHTML = '';
  if (!d.itens.length) lista.innerHTML = '<li class="fraco" style="cursor:default">A mochila está vazia.</li>';
  d.itens.forEach((it, i) => {
    const li = document.createElement('li');
    li.style.animationDelay = i * 35 + 'ms';
    li.className = it.item === invSel ? 'sel' : '';
    li.innerHTML = `<span class="n">${esc(it.nome)}</span><span class="q">${it.qtd}x</span><span class="p">${(it.peso * it.qtd).toFixed(1)} kg</span>`;
    li.onclick = () => { invSel = it.item; inventario(inv); };
    lista.appendChild(li);
  });
  detalhe();
  const chao = $('#inv-chao');
  chao.innerHTML = d.chao.length ? '' : '<li class="vazio">Nada por aqui.</li>';
  d.chao.forEach((c) => {
    const li = document.createElement('li');
    li.textContent = `${c.qtd}x ${c.nome} · pegar`;
    li.onclick = () => enviar('inv_pegar', { id: c.id });
    chao.appendChild(li);
  });
}
function detalhe() {
  const box = $('#inv-detalhe');
  const it = inv && inv.itens.find((x) => x.item === invSel);
  if (!it) { box.innerHTML = '<p class="fraco">Escolha um item.</p>'; return; }
  const opcoes = inv.perto.map((p) => `<option value="${p.id}">${esc(p.nome)} (${p.id})</option>`).join('');
  box.innerHTML = `<p class="sobre" style="margin:0">${it.qtd}x · ${it.peso} kg cada</p><h3>${esc(it.nome)}</h3>
    <label style="margin:0">Quantidade<input id="inv-qtd" type="number" min="1" max="${it.qtd}" value="1"></label>
    ${it.usavel ? '<button class="primario" id="inv-usar">Usar</button>' : ''}
    <div class="linha2"><button class="secundario" id="inv-largar">Largar</button>
    <button class="secundario" id="inv-dar" ${opcoes ? '' : 'disabled style="opacity:.4"'}>Dar</button></div>
    ${opcoes ? `<select id="inv-alvo">${opcoes}</select>` : '<p class="fraco" style="font-size:13px;margin:0">Ninguém perto para dar.</p>'}`;
  const qtd = () => Number($('#inv-qtd').value) || 1;
  if (it.usavel) $('#inv-usar').onclick = () => enviar('inv_usar', { item: it.item });
  $('#inv-largar').onclick = () => enviar('inv_largar', { item: it.item, qtd: qtd() });
  if (opcoes) $('#inv-dar').onclick = () => enviar('inv_dar', { item: it.item, qtd: qtd(), alvo: Number($('#inv-alvo').value) });
}

// ---------- banco ----------
let aba = 'depositar';
const nomesAba = { depositar: 'Depositar', sacar: 'Sacar', transferir: 'Transferir' };
function banco(d) {
  const novo = $('#banco').classList.contains('oculto');
  mostrar($('#banco'), true);
  if (novo) setTimeout(() => $('#banco-form input[name="valor"]').focus(), 60);
  $('#banco-agencia').textContent = d.agencia;
  $('#banco-conta').textContent = '· nº ' + d.conta;
  $('#banco-saldo').textContent = dinheiro(d.banco);
  $('#banco-carteira').textContent = dinheiro(d.carteira);
  const ex = $('#banco-extrato');
  ex.innerHTML = (d.extrato || []).length ? '' : '<li class="fraco">Sem movimentações.</li>';
  (d.extrato || []).forEach((e) => {
    const li = document.createElement('li');
    const data = new Date(e.quando * 1000).toLocaleString('pt-BR', { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' });
    li.innerHTML = `<div>${esc(e.detalhe)}<small>${data}</small></div><span class="v ${e.valor > 0 ? 'mais' : ''}">${e.valor > 0 ? '+' : '−'} ${dinheiro(Math.abs(e.valor))}</span>`;
    ex.appendChild(li);
  });
}
document.querySelectorAll('.abas button').forEach((b) => b.onclick = () => {
  aba = b.dataset.aba;
  document.querySelectorAll('.abas button').forEach((x) => x.classList.toggle('ativo', x === b));
  mostrar($('#banco-conta-campo'), aba === 'transferir');
  $('#banco-ok').textContent = nomesAba[aba];
});
$('#banco-form').onsubmit = (e) => {
  e.preventDefault();
  const f = new FormData(e.target);
  const valor = Number(f.get('valor'));
  if (aba === 'transferir') enviar('banco_transferir', { conta: Number(f.get('conta')), valor });
  else enviar('banco_' + aba, { valor });
  e.target.reset();
};

// ---------- abrir/fechar ----------
function fecharTela(tela) {
  mostrar($('#' + tela), false);
  if (tela === 'inventario') invSel = null;
}
document.querySelectorAll('[data-fechar]').forEach((b) => b.onclick = () => enviar('fechar'));
// ---------- teclado (o jogo manda as teclas para a página: Tab, setas, Enter, Esc) ----------
function telaAberta() {
  return ['#personagens', '#inventario', '#banco'].map((q) => $(q)).find((el) => !el.classList.contains('oculto'));
}
function focaveis(tela) {
  return [...tela.querySelectorAll('li[tabindex], input:not(.oculto input), button, select')]
    .filter((el) => el.offsetParent !== null && !el.disabled);
}
function mover(passo) {
  const tela = telaAberta();
  if (!tela) return;
  const l = focaveis(tela);
  if (!l.length) return;
  const i = l.indexOf(document.activeElement);
  l[(i + passo + l.length) % l.length].focus();
}
window.addEventListener('keydown', (e) => {
  const el = document.activeElement;
  if (e.key === 'Escape') {
    if ($('#personagens').classList.contains('oculto')) enviar('fechar');
  } else if (e.key === 'Tab') {
    e.preventDefault();
    mover(e.shiftKey ? -1 : 1);
  } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    if (el && el.tagName === 'SELECT') return;
    e.preventDefault();
    mover(e.key === 'ArrowDown' ? 1 : -1);
  } else if (e.key === 'Enter' && el && (el.tagName === 'LI' || (el.tagName === 'BUTTON' && !e.isTrusted))) {
    e.preventDefault();
    el.click(); // Enter num personagem entra; Enter vindo do jogo não "clica" botão sozinho
  }
});

const acoes = {
  hud, notify: nota, anuncio, dica, personagens, inventario, banco,
  identidade: () => fecharTela('personagens'),
  fechar: (_, m) => fecharTela(m.tela),
};
window.addEventListener('message', (e) => {
  const m = e.data || {};
  const f = acoes[m.tipo];
  if (f) f(m.dados, m);
});
