// rp-base: telas. Recebe {tipo, dados} do client/main.lua e responde com fetch para os RegisterNUICallback.
// O que o jogo manda para a página: mouse (mexer, botão esquerdo, roda) e teclado (letras, Tab, Enter, Esc,
// Backspace, setas para cima/baixo). Por isso arrastar é feito à mão (mousedown/mousemove/mouseup) e o menu
// do item abre com um clique normal (botão direito também serve, quando existir).
const $ = (s, r = document) => r.querySelector(s);
const $$ = (s, r = document) => [...r.querySelectorAll(s)];
const recurso = typeof GetParentResourceName === 'function' ? GetParentResourceName() : 'rp-base';
const enviar = (nome, dados = {}) =>
  fetch(`https://${recurso}/${nome}`, { method: 'POST', body: JSON.stringify(dados) }).catch(() => {});
const dinheiro = (v) => '$ ' + Math.floor(Number(v) || 0).toLocaleString('pt-BR');
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const mostrar = (el, sim) => el.classList.toggle('oculto', !sim);
const icone = (n) => `<svg class="ic"><use href="#i-${n}"/></svg>`;
const rem = () => parseFloat(getComputedStyle(document.documentElement).fontSize) || 100;
const calmo = matchMedia('(prefers-reduced-motion: reduce)').matches;

// toca uma animação de classe de novo (tira, força o cálculo, põe)
function piscar(el, classe, ms = 700) {
  el.classList.remove(classe); void el.offsetWidth; el.classList.add(classe);
  clearTimeout(el['_t' + classe]);
  el['_t' + classe] = setTimeout(() => el.classList.remove(classe), ms);
}
// número que corre até o valor novo
function contar(el, para, fmt = (v) => Math.round(v), ms = 600) {
  const de = el._v ?? para;
  el._v = para;
  cancelAnimationFrame(el._raf);
  if (de === para || calmo) { el.textContent = fmt(para); return; }
  const t0 = performance.now();
  const passo = (t) => {
    const k = Math.min(1, (t - t0) / ms), e = 1 - Math.pow(1 - k, 4);
    el.textContent = fmt(de + (para - de) * e);
    if (k < 1) el._raf = requestAnimationFrame(passo);
  };
  el._raf = requestAnimationFrame(passo);
}

// ---------- abrir/fechar telas cheias (com saída animada) ----------
const saindo = {};
function abrirTela(el) {
  clearTimeout(saindo[el.id]);
  el.classList.remove('sai');
  const novo = el.classList.contains('oculto');
  mostrar(el, true);
  document.body.classList.add('cheia');
  return novo;
}
function fecharTela(tela) {
  const el = $('#' + tela);
  if (!el || el.classList.contains('oculto')) return;
  if (tela === 'inventario') { invSel = null; fecharMenus(); cancelarArrasto(); }
  el.classList.add('sai');
  clearTimeout(saindo[tela]);
  saindo[tela] = setTimeout(() => { mostrar(el, false); el.classList.remove('sai'); }, calmo ? 0 : 260);
  document.body.classList.toggle('cheia', !!telaAberta());
}

// ---------- HUD ----------
let hudAnt = null, ident = null;
function hud(d) {
  const el = $('#hud');
  if (el.classList.contains('oculto')) { mostrar(el, true); piscar(el, 'entra', 1700); }
  const pct = { vida: (d.vida / (d.vidaMax || 200)) * 100, colete: d.colete, fome: d.fome, sede: d.sede };
  for (const [k, v] of Object.entries(pct)) {
    const box = $(`#hud [data-k="${k}"]`);
    const n = Math.max(0, Math.min(100, Math.round(v || 0)));
    const antes = hudAnt ? hudAnt.pct[k] : null;
    contar($('.n', box), n, Math.round, 350);
    box.style.setProperty('--p', n / 100);
    box.classList.toggle('baixo', k !== 'colete' && n <= 20);
    if (k === 'colete') box.classList.toggle('vazio', n <= 0);
    if (antes != null && n < antes) piscar(box, 'bate', 520);
    else if (antes != null && n > antes) piscar(box, 'sobe', 720);
    pct[k] = n;
  }
  $('#hud-hora').textContent = d.hora || '--:--';
  for (const g of ['carteira', 'banco']) {
    const box = $(`#hud .stat[data-g="${g}"]`), v = Math.floor(Number(d[g]) || 0);
    const antes = hudAnt ? hudAnt[g] : null;
    contar($('b', box), v, dinheiro, 700);
    if (antes != null && v !== antes) {
      piscar(box, 'troca', 620);
      $('.delta', box)?.remove();
      const dl = document.createElement('em');
      dl.className = 'delta' + (v < antes ? ' menos' : '');
      dl.textContent = (v < antes ? '- ' : '+ ') + dinheiro(Math.abs(v - antes));
      box.appendChild(dl);
      setTimeout(() => dl.remove(), 2300);
    }
  }
  $('#hud-voz').classList.toggle('ativa', !!d.falando);
  $('#hud-id').textContent = `ID ${d.id} · Passaporte ${d.personagem}`;
  hudAnt = { pct, carteira: Math.floor(Number(d.carteira) || 0), banco: Math.floor(Number(d.banco) || 0), personagem: d.personagem };
  if (d.personagem && d.personagem !== persId) trocarPersonagem(d.personagem);
  if (!$('#inventario').classList.contains('oculto')) centroInv();
}

// ---------- notificações ----------
const titulos = { sucesso: 'Feito', erro: 'Não deu', aviso: 'Atenção', info: 'Aviso' };
function tirarNota(el) {
  if (el._saiu) return;
  el._saiu = true;
  el.style.height = el.offsetHeight + 'px';
  void el.offsetWidth;
  el.classList.add('sai');
  el.style.height = '0px';
  setTimeout(() => el.remove(), 380);
}
function nota(d) {
  const tipo = titulos[d.tipo] ? d.tipo : 'info', tempo = 4500;
  const el = document.createElement('div');
  el.className = 'nota ' + tipo;
  el.innerHTML = `<div class="selo">${icone(tipo)}</div><div class="corpo"><b>${titulos[tipo]}</b><p>${esc(d.texto)}</p></div><i class="tempo" style="animation-duration:${tempo}ms"></i>`;
  const lista = $('#notas');
  lista.prepend(el);
  $$('.nota', lista).filter((n) => !n._saiu).slice(5).forEach(tirarNota);
  setTimeout(() => tirarNota(el), tempo);
}

let anuncioTimer;
function anuncio(d) {
  const el = $('#anuncio');
  el.classList.remove('sai');
  mostrar(el, false); void el.offsetWidth; // reinicia a animação
  $('p span', el).textContent = d.texto;
  $('em', el).textContent = d.por || 'Servidor';
  mostrar(el, true);
  clearTimeout(anuncioTimer);
  anuncioTimer = setTimeout(() => {
    el.classList.add('sai');
    anuncioTimer = setTimeout(() => { mostrar(el, false); el.classList.remove('sai'); }, 420);
  }, 9000);
}

let dicaTimer;
function dica(d) {
  const el = $('#dica');
  clearTimeout(dicaTimer);
  if (!d) {
    if (el.classList.contains('oculto')) return;
    el.classList.add('sai');
    dicaTimer = setTimeout(() => { mostrar(el, false); el.classList.remove('sai'); }, 230);
    return;
  }
  el.classList.remove('sai');
  mostrar(el, false); void el.offsetWidth;
  $('kbd span', el).textContent = d.tecla;
  $('.txt span', el).textContent = d.texto;
  mostrar(el, true);
}

// ---------- personagens ----------
let sexo = 'M';
let persUltimo = '';
function personagens(d) {
  // v116c: a mesma lista de novo com a tela já aberta (o servidor reenviou): não redesenha nada, a tela não pisca
  const chave = JSON.stringify(d || {});
  const el = $('#personagens');
  if (chave === persUltimo && !el.classList.contains('oculto') && !el.classList.contains('sai')) return;
  persUltimo = chave;
  const novo = abrirTela(el);
  const lista = $('#pers-lista');
  lista.classList.remove('indo');
  lista.innerHTML = '';
  const n = (d.lista || []).length, max = Number(d.max) || n;
  (d.lista || []).forEach((p, i) => {
    const li = document.createElement('li');
    li.style.setProperty('--n', i);
    const grupos = (p.grupos || []).map((g) => `<b>${esc(g)}</b>`).join('');
    li.innerHTML = `<span class="idx pa-display pa-num">${String(i + 1).padStart(2, '0')}</span>
      <div><div class="nome pa-display">${esc(p.nome)} ${esc(p.sobrenome)}</div>
      <div class="meta"><span>${Number(p.idade) || 0} anos</span><span>${p.sexo === 'F' ? 'Feminino' : 'Masculino'}</span><span>${dinheiro(p.dinheiro)}</span>${grupos}</div></div>
      <span class="ir pa-gold"><span class="pa-display">Entrar</span><kbd class="pa-kbd">Enter</kbd></span>`;
    li.tabIndex = 0;
    li.onclick = () => {
      if (lista.classList.contains('indo')) return;
      lista.classList.add('indo'); li.classList.add('indo');
      enviar('escolher', { id: p.id });
      setTimeout(() => lista.classList.remove('indo') || li.classList.remove('indo'), 4000); // se o servidor não deixar entrar
    };
    lista.appendChild(li);
  });
  for (let i = n; i < max; i++) {
    const li = document.createElement('li');
    li.className = 'livre';
    li.style.setProperty('--n', i);
    li.innerHTML = `<span class="idx pa-display pa-num">${String(i + 1).padStart(2, '0')}</span>
      <div><div class="nome pa-display">Vaga livre</div><div class="meta"><span>Crie um personagem ao lado</span></div></div>`;
    li.onclick = () => $('#pers-form input[name="nome"]').focus();
    lista.appendChild(li);
  }
  if (!novo) $$('li', lista).forEach((li) => (li.style.animation = 'none'));
  $('#pers-vagas').innerHTML = Array.from({ length: max }, (_, i) => `<i class="${i < n ? 'usada' : ''}" style="--n:${i}"></i>`).join('');
  $('#pers-cont').textContent = `${n} de ${max}`;
  $('#pers-form').classList.toggle('cheio', n >= max);
  $('#pers-erro').textContent = d.erro || (n >= max ? 'Você chegou no limite de personagens.' : '');
  // dá para fazer tudo pelo teclado: já começa no primeiro campo (ou no primeiro personagem)
  setTimeout(() => {
    const alvo = n >= max ? lista.querySelector('li') : (d.erro ? null : $('#pers-form input[name="nome"]'));
    if (alvo && !document.activeElement?.matches('#pers-form input')) alvo.focus({ preventScroll: true });
  }, 60);
}
$$('.sexo button').forEach((b) => b.onclick = () => {
  sexo = b.dataset.sexo;
  $$('.sexo button').forEach((x) => x.classList.toggle('ativo', x === b));
  $('.sexo').classList.toggle('f', sexo === 'F');
});
function previaNome() {
  const f = $('#pers-form'), box = $('#pers-previa');
  const txt = `${f.nome.value} ${f.sobrenome.value}`.trim();
  const sp = $('span', box);
  sp.textContent = txt || 'Seu nome';
  sp.style.transform = '';
  if (sp.offsetWidth > box.clientWidth) sp.style.transform = `scale(${box.clientWidth / sp.offsetWidth})`; // nome comprido encolhe para caber
  box.classList.toggle('vazia', !txt);
  piscar(box, 'toque', 300);
}
$('#pers-form').addEventListener('input', previaNome);
previaNome();
$('#pers-form').onsubmit = (e) => {
  e.preventDefault();
  const f = new FormData(e.target);
  $('#pers-erro').textContent = '';
  enviar('criar', { nome: f.get('nome'), sobrenome: f.get('sobrenome'), idade: Number(f.get('idade')), sexo });
};

// ---------- inventário ----------
// O servidor guarda só "item -> quantidade". Em que quadrado cada item fica (e os 5 do acesso rápido) é
// gosto de quem joga: fica guardado aqui na página, por personagem.
const N_GRADE = 25, N_AT = 5, N_CHAO = 25;
// arte: plus-a/itens/<item>.svg (mesmo nome do Config.itens); sem arquivo, cai no genérico
const arte = (item) => `plus-a/itens/${encodeURIComponent(item)}.svg`;
const imgArte = (item) => `<img class="arte" src="${arte(item)}" alt="" draggable="false" onerror="this.onerror=null;this.src='plus-a/itens/generico.svg'">`;
const kg = (v) => (Math.round(v * 10) / 10).toLocaleString('pt-BR', { minimumFractionDigits: 1, maximumFractionDigits: 1 });
let inv = null, invSel = null, persId = 0, arranjo = {}, preferido = {}, ultimoAtalho = [];
const guarda = {
  ler(k, padrao) { try { return JSON.parse(localStorage.getItem(k)) ?? padrao; } catch { return padrao; } },
  por(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* sem armazenamento: vale só nesta sessão */ } },
};
function trocarPersonagem(id) {
  persId = id;
  arranjo = guarda.ler(`rp-base:slots:${id}`, {});
  ultimoAtalho = guarda.ler(`rp-base:atalhos:${id}`, []);
  enviar('inv_atalhos', { itens: Array.from({ length: N_AT }, (_, i) => ultimoAtalho[i]?.item || false) });
}
function salvarArranjo() {
  guarda.por(`rp-base:slots:${persId}`, arranjo);
  if (!inv) return;
  ultimoAtalho = Array.from({ length: N_AT }, (_, i) => {
    const it = inv.itens.find((x) => arranjo[x.item] === N_GRADE + i);
    return it && it.usavel ? { item: it.item, nome: it.nome } : null;
  });
  guarda.por(`rp-base:atalhos:${persId}`, ultimoAtalho);
  enviar('inv_atalhos', { itens: ultimoAtalho.map((a) => (a ? a.item : false)) });
}
// todo item que você tem fica em um quadrado só; item novo vai para o primeiro livre da mochila
function arrumar() {
  const tem = new Set(inv.itens.map((i) => i.item)), usados = new Map();
  for (const it of inv.itens) {
    const s = arranjo[it.item];
    if (Number.isInteger(s) && s >= 0 && !usados.has(s)) usados.set(s, it.item);
    else delete arranjo[it.item];
  }
  for (const it of inv.itens) {
    if (it.item in arranjo) continue;
    let s = preferido[it.item];
    delete preferido[it.item];
    if (s == null || usados.has(s)) { s = 0; while (usados.has(s) || (s >= N_GRADE && s < N_GRADE + N_AT)) s++; }
    arranjo[it.item] = s; usados.set(s, it.item);
  }
  // lembrança de item que acabou: vale enquanto ninguém ocupar o lugar
  for (const [item, s] of Object.entries(arranjo)) if (!tem.has(item) && usados.has(s)) delete arranjo[item];
}
function fazerSlots(caixa, n, base) {
  while (caixa.children.length < n) {
    const i = caixa.children.length, el = document.createElement('div');
    el.className = 'slot';
    el.dataset.slot = base + i;
    el.style.setProperty('--d', (i % 5) + Math.floor(i / 5) * 2);
    caixa.appendChild(el);
  }
}
function porSlot(caixa, el, it, tecla, abrindo, chave) {
  const antes = el.dataset.chave || '';
  const fixo = tecla ? `<kbd class="pa-kbd tc">${tecla}</kbd>` : '';
  if (!it) {
    if (antes || !el._feito) el.innerHTML = fixo;
    el._feito = true;
    el.classList.remove('tem', 'sel', 'origem');
    delete el.dataset.chave; delete el.dataset.qtd;
    return;
  }
  el._feito = true;
  if (antes !== chave) {
    el.innerHTML = `${fixo}${imgArte(it.item)}<span class="qt pa-num"></span><span class="nm">${esc(it.nome)}</span>`;
    el.dataset.chave = chave;
    el.classList.add('tem');
    el.classList.remove('origem');
    if (!abrindo) piscar(el, 'chega', 500);
  } else if (Number(el.dataset.qtd) !== it.qtd && !abrindo) piscar(el, 'muda', 520);
  el.dataset.qtd = it.qtd;
  $('.qt', el).innerHTML = it.qtd > 1 ? `<small>×</small>${it.qtd}` : '';
}
function centroInv() {
  $('#inv-nome').textContent = ident ? `${ident.nome} ${ident.sobrenome}` : '';
  const partes = [];
  if (hudAnt) partes.push(`Passaporte ${hudAnt.personagem}`, `Carteira ${dinheiro(hudAnt.carteira)}`);
  $('#inv-sub').textContent = partes.join(' · ');
}
function inventario(d) {
  const abrindo = abrirTela($('#inventario'));
  inv = d;
  d.itens = d.itens || []; d.chao = d.chao || []; d.perto = d.perto || [];
  if (abrindo) { invSel = null; fecharMenus(); }
  arrumar();
  guarda.por(`rp-base:slots:${persId}`, arranjo);
  // peso
  contar($('#inv-peso'), d.peso, kg, 500);
  $('#inv-max').textContent = `/ ${kg(d.max)} kg`;
  const p = Math.min(1, d.peso / (d.max || 1));
  $('#inv-peso-barra').style.setProperty('--p', p);
  $('#inv-peso-barra').parentElement.classList.toggle('cheio', p >= 0.9);
  // mochila e acesso rápido
  const grade = $('#inv-grade'), at = $('#inv-atalhos');
  const maior = Math.max(-1, ...d.itens.map((i) => arranjo[i.item]));
  const extra = maior >= N_GRADE + N_AT ? Math.ceil((maior + 1 - N_GRADE - N_AT) / 5) * 5 : 0;
  fazerSlots(grade, N_GRADE + extra, 0);
  $$('.slot', grade).forEach((el, i) => { if (i >= N_GRADE) el.dataset.slot = i + N_AT; });
  fazerSlots(at, N_AT, N_GRADE);
  const em = {};
  for (const it of d.itens) em[arranjo[it.item]] = it;
  for (const el of [...$$('.slot', grade), ...$$('.slot', at)]) {
    const s = Number(el.dataset.slot), it = em[s];
    porSlot(null, el, it, s >= N_GRADE && s < N_GRADE + N_AT ? s - N_GRADE + 1 : 0, abrindo, it ? it.item : '');
    el.classList.toggle('sel', !!it && it.item === invSel);
  }
  if (invSel && !d.itens.some((i) => i.item === invSel)) { invSel = null; fecharMenus(); }
  // quem está perto (dar)
  const dar = $('#inv-dar'), assin = d.perto.slice(0, 3).map((x) => x.id + ':' + x.nome).join('|') || '-';
  if (dar.dataset.assin !== assin) {
    dar.dataset.assin = assin;
    dar.innerHTML = d.perto.length
      ? d.perto.slice(0, 3).map((x, i) => `<div class="zona" data-alvo="${Number(x.id)}" style="--n:${i}"><div class="selo pa-gold">${icone('pessoa')}</div><div><b class="pa-display">Dar a ${esc(x.nome)}</b><span>Solte um item aqui</span></div></div>`).join('')
      : `<div class="zona ninguem"><div class="selo">${icone('pessoa')}</div><div><b class="pa-display">Ninguém por perto</b><span>Chegue perto de alguém para dar um item</span></div></div>`;
  }
  // chão
  const chao = $('#inv-chao');
  fazerSlots(chao, Math.max(N_CHAO, Math.ceil(d.chao.length / 5) * 5), 0);
  $$('.slot', chao).forEach((el, i) => {
    const c = d.chao[i];
    porSlot(null, el, c, 0, abrindo, c ? 'c' + c.id : '');
    if (c) el.dataset.cid = c.id; else delete el.dataset.cid;
  });
  $('#inv-chao-n').textContent = d.chao.length;
  centroInv();
  if (abrindo) salvarArranjo();
}

// --- menu do item e "quanto?" ---
let menu = null, qtd = null;
function fecharMenus() {
  menu = null; qtd = null;
  mostrar($('#inv-menu'), false); mostrar($('#inv-qtd'), false);
  $$('#inventario .slot.sel').forEach((s) => s.classList.remove('sel'));
}
function porPerto(caixa, x, y) {
  mostrar(caixa, false); void caixa.offsetWidth; mostrar(caixa, true);
  const r = rem(), w = caixa.offsetWidth, h = caixa.offsetHeight;
  caixa.style.left = Math.max(0.2 * r, Math.min(innerWidth - w - 0.2 * r, x)) + 'px';
  caixa.style.top = Math.max(0.2 * r, Math.min(innerHeight - h - 0.2 * r, y)) + 'px';
}
function abrirMenu(el, it) {
  qtd = null; mostrar($('#inv-qtd'), false);
  invSel = it.item;
  $$('#inventario .slot').forEach((s) => s.classList.toggle('sel', s === el));
  const ops = [];
  if (it.usavel) ops.push({ a: 'usar', t: 'Usar', c: 'forte', k: 'Enter' });
  for (const p of inv.perto.slice(0, 3)) ops.push({ a: 'dar', alvo: p.id, nome: p.nome, t: `Dar a ${p.nome}` });
  ops.push({ a: 'largar', t: it.qtd > 1 ? 'Largar…' : 'Largar', c: 'perigo' });
  menu = { it, ops, foco: 0, el };
  const box = $('#inv-menu');
  box.innerHTML = `<div class="cabm"><b class="pa-display">${esc(it.nome)}</b><span>${it.qtd} un. · ${kg(it.peso)} kg cada</span></div>` +
    ops.map((o, i) => `<button type="button" class="${o.c || ''}${i === 0 ? ' foco' : ''}" data-i="${i}" style="--n:${i}"><span>${esc(o.t)}</span>${o.k ? `<kbd class="pa-kbd">${o.k}</kbd>` : ''}</button>`).join('');
  const r = el.getBoundingClientRect();
  porPerto(box, r.left + r.width * 0.56, r.top + r.height * 0.56);
}
function focoMenu(passo) {
  if (!menu) return;
  menu.foco = (menu.foco + passo + menu.ops.length) % menu.ops.length;
  $$('#inv-menu button').forEach((b, i) => b.classList.toggle('foco', i === menu.foco));
}
function acaoMenu(i) {
  if (!menu) return;
  const o = menu.ops[i], it = menu.it, r = menu.el.getBoundingClientRect();
  if (!o) return;
  if (o.a === 'usar') return usar(it);
  pedirQtd(o.a, it, o.alvo, o.nome, r.left + r.width * 0.56, r.top + r.height * 0.56);
}
$('#inv-menu').addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) acaoMenu(Number(b.dataset.i)); });
$('#inv-menu').addEventListener('mousemove', (e) => {
  const b = e.target.closest('button');
  if (b && menu && menu.foco !== Number(b.dataset.i)) { menu.foco = Number(b.dataset.i); focoMenu(0); }
});
function usar(it) {
  const el = $(`#inventario .slot[data-chave="${CSS.escape(it.item)}"]`);
  if (el) piscar(el, 'usa', 520);
  fecharMenus();
  enviar('inv_usar', { item: it.item });
}
function mandarQtd(acao, it, alvo, n) {
  if (acao === 'dar') enviar('inv_dar', { item: it.item, qtd: n, alvo });
  else enviar('inv_largar', { item: it.item, qtd: n });
}
function pedirQtd(acao, it, alvo, nome, x, y) {
  mostrar($('#inv-menu'), false); menu = null;
  if (it.qtd <= 1) { fecharMenus(); return mandarQtd(acao, it, alvo, 1); }
  qtd = { acao, it, alvo, n: 1, digitado: '' };
  const box = $('#inv-qtd'), verbo = acao === 'dar' ? 'Dar' : 'Largar';
  box.innerHTML = `<p class="pa-kicker">${acao === 'dar' ? 'Dar a ' + esc(nome) : 'Largar no chão'} · ${esc(it.nome)}</p>
    <div class="conta"><button type="button" data-q="-1">–</button><b class="pa-display pa-num"></b><button type="button" data-q="1">+</button></div>
    <div class="faixa"><i></i></div>
    <div class="acoes"><button type="button" class="tudo" data-q="tudo">Tudo</button><button type="button" class="pa-gold botao" data-q="ok"><span class="pa-display">${verbo}</span><kbd class="pa-kbd">Enter</kbd></button></div>`;
  porPerto(box, x, y);
  porQtd(1);
}
function porQtd(n) {
  if (!qtd) return;
  qtd.n = Math.max(1, Math.min(qtd.it.qtd, Math.round(n) || 1));
  const b = $('#inv-qtd .conta b');
  b.innerHTML = `${qtd.n}<small>/ ${qtd.it.qtd}</small>`;
  piscar(b, 'toque', 260);
  $('#inv-qtd .faixa i').style.setProperty('--p', qtd.n / qtd.it.qtd);
}
function confirmarQtd() {
  if (!qtd) return;
  const q = qtd;
  fecharMenus();
  mandarQtd(q.acao, q.it, q.alvo, q.n);
}
$('#inv-qtd').addEventListener('click', (e) => {
  if (!qtd) return;
  const faixa = e.target.closest('.faixa');
  if (faixa) { const r = faixa.getBoundingClientRect(); qtd.digitado = ''; return porQtd(Math.ceil(((e.clientX - r.left) / r.width) * qtd.it.qtd)); }
  const q = e.target.closest('button')?.dataset.q;
  if (!q) return;
  qtd.digitado = '';
  if (q === 'ok') confirmarQtd();
  else if (q === 'tudo') porQtd(qtd.it.qtd);
  else porQtd(qtd.n + Number(q));
});

// --- arrastar e soltar (feito à mão: o jogo manda mexer/apertar/soltar do mouse) ---
let arr = null, ultimoClique = { chave: '', t: 0 };
const fantasma = $('#inv-fantasma');
function cancelarArrasto() {
  if (arr && arr.ativo) soltarVisual();
  arr = null;
  mostrar(fantasma, true); fantasma.className = 'oculto';
}
function soltarVisual() {
  $('#inventario').classList.remove('arrastando');
  $$('#inventario .alvo').forEach((x) => x.classList.remove('alvo'));
  $$('#inventario .origem').forEach((x) => x.classList.remove('origem'));
}
function alvoEm(x, y, a) {
  const el = document.elementFromPoint(x, y);
  if (!el || !el.closest('#inventario')) return null;
  const slot = el.closest('#inv-grade .slot, #inv-atalhos .slot');
  if (slot && slot !== a.el) return { tipo: 'slot', el: slot, slot: Number(slot.dataset.slot) };
  if (a.tipo === 'inv') {
    const zona = el.closest('.zona[data-alvo]');
    if (zona) return { tipo: 'dar', el: zona, alvo: Number(zona.dataset.alvo), nome: $('b', zona).textContent.replace(/^Dar a /i, '') };
    const chao = el.closest('[data-solta="chao"]');
    if (chao) return { tipo: 'chao', el: chao };
  } else {
    const moch = el.closest('[data-solta="mochila"]');
    if (moch) return { tipo: 'mochila', el: moch };
  }
  return null;
}
function moverFantasma(a, x, y) {
  const vx = x - a.x;
  a.giro = (a.giro || 0) * 0.8 + Math.max(-16, Math.min(16, vx * 0.9)) * 0.2;
  a.x = x; a.y = y;
  fantasma.style.transform = `translate(${x}px,${y}px) rotate(${a.giro.toFixed(2)}deg) scale(1.14)`;
}
$('#inventario').addEventListener('mousedown', (e) => {
  if (e.button !== 0) return;
  if (e.target.closest('#inv-menu, #inv-qtd')) return;
  const s = e.target.closest('.slot.tem');
  if (!s) { fecharMenus(); return; }
  e.preventDefault();
  document.activeElement?.blur?.();
  const doChao = !!s.closest('#inv-chao');
  const it = doChao ? inv.chao.find((c) => String(c.id) === s.dataset.cid) : inv.itens.find((i) => i.item === s.dataset.chave);
  if (!it) return;
  arr = { tipo: doChao ? 'chao' : 'inv', it, el: s, slot: Number(s.dataset.slot), x0: e.clientX, y0: e.clientY, x: e.clientX, y: e.clientY, ativo: false };
});
window.addEventListener('mousemove', (e) => {
  if (!arr) return;
  const a = arr;
  if (!a.ativo) {
    if (Math.hypot(e.clientX - a.x0, e.clientY - a.y0) < 0.06 * rem()) return;
    a.ativo = true;
    fecharMenus();
    a.el.classList.add('origem');
    $('#inventario').classList.add('arrastando');
    fantasma.className = '';
    fantasma.style.transition = '';
    fantasma.innerHTML = `<img src="${$('.arte', a.el).src}" alt="">` + (a.it.qtd > 1 ? `<span class="qt pa-num">×${a.it.qtd}</span>` : '');
  }
  moverFantasma(a, e.clientX, e.clientY);
  const alvo = alvoEm(e.clientX, e.clientY, a);
  if ((alvo && alvo.el) !== a.sobre) {
    a.sobre?.classList.remove('alvo');
    a.sobre = alvo ? alvo.el : null;
    a.sobre?.classList.add('alvo');
  }
});
window.addEventListener('mouseup', (e) => {
  if (!arr) return;
  const a = arr;
  arr = null;
  if (!a.ativo) return clicarSlot(a);
  const alvo = alvoEm(e.clientX, e.clientY, a);
  soltarVisual();
  if (!alvo) { // volta para o lugar
    const r = a.el.getBoundingClientRect();
    fantasma.classList.add('volta');
    fantasma.style.transform = `translate(${r.left + r.width / 2}px,${r.top + r.height * 0.45}px) scale(.72)`;
    fantasma.style.opacity = '0.2';
    setTimeout(() => { fantasma.className = 'oculto'; fantasma.style.opacity = ''; }, calmo ? 0 : 320);
    return;
  }
  fantasma.className = 'oculto';
  if (a.tipo === 'chao') {
    if (alvo.tipo === 'slot' && !alvo.el.classList.contains('tem') && !inv.itens.some((i) => i.item === a.it.item)) preferido[a.it.item] = alvo.slot;
    return enviar('inv_pegar', { id: a.it.id });
  }
  if (alvo.tipo === 'slot') {
    const outro = inv.itens.find((i) => arranjo[i.item] === alvo.slot);
    for (const [item, s] of Object.entries(arranjo)) if (s === alvo.slot) delete arranjo[item]; // lembrança de item que acabou
    arranjo[a.it.item] = alvo.slot;
    if (outro) arranjo[outro.item] = a.slot;
    salvarArranjo();
    inventario(inv);
    piscar(alvo.el, 'chega', 500);
    if (outro) piscar(a.el, 'chega', 500);
    return;
  }
  pedirQtd(alvo.tipo === 'dar' ? 'dar' : 'largar', a.it, alvo.alvo, alvo.nome, e.clientX - 0.3 * rem(), e.clientY - 0.3 * rem());
});
function clicarSlot(a) {
  if (a.tipo === 'chao') return enviar('inv_pegar', { id: a.it.id });
  const agora = performance.now(), duplo = ultimoClique.chave === a.it.item && agora - ultimoClique.t < 400;
  ultimoClique = { chave: a.it.item, t: agora };
  if (duplo && a.it.usavel) { ultimoClique.t = 0; return usar(a.it); }
  if (menu && menu.it.item === a.it.item && !duplo) return fecharMenus();
  abrirMenu(a.el, a.it);
}
$('#inventario').addEventListener('contextmenu', (e) => {
  e.preventDefault();
  const s = e.target.closest('#inv-grade .slot.tem, #inv-atalhos .slot.tem');
  const it = s && inv.itens.find((i) => i.item === s.dataset.chave);
  if (it) abrirMenu(s, it);
});
// teclas dentro do inventário; devolve true se tratou
function teclaInv(e) {
  const k = e.key;
  if (qtd) {
    if (/^\d$/.test(k)) { qtd.digitado = (qtd.digitado + k).slice(-3); porQtd(Number(qtd.digitado)); }
    else if (k === 'Backspace') { qtd.digitado = qtd.digitado.slice(0, -1); porQtd(Number(qtd.digitado) || 1); }
    else if (k === 'ArrowUp' || k === 'ArrowDown') { qtd.digitado = ''; porQtd(qtd.n + (k === 'ArrowUp' ? 1 : -1)); }
    else if (k === 'Enter') confirmarQtd();
    else if (k === 'Escape') fecharMenus();
    else return false;
    return true;
  }
  if (menu) {
    if (k === 'ArrowUp' || k === 'ArrowDown') focoMenu(k === 'ArrowDown' ? 1 : -1);
    else if (k === 'Enter') acaoMenu(menu.foco);
    else if (k === 'Escape') fecharMenus();
    else if (k !== 'Tab' && !/^[1-5]$/.test(k)) return false;
    if (k !== 'Tab' && !/^[1-5]$/.test(k)) return true;
  }
  if (/^[1-5]$/.test(k)) {
    const it = inv && inv.itens.find((i) => arranjo[i.item] === N_GRADE + Number(k) - 1);
    if (it && it.usavel) usar(it);
    return true;
  }
  if (k === 'Tab') { // passa de item em item, abrindo as opções
    const com = [...$$('#inv-grade .slot.tem'), ...$$('#inv-atalhos .slot.tem')];
    if (!com.length) return true;
    const i = com.findIndex((s) => s.dataset.chave === invSel);
    const el = com[(i + (e.shiftKey ? -1 : 1) + com.length) % com.length];
    abrirMenu(el, inv.itens.find((x) => x.item === el.dataset.chave));
    return true;
  }
  return false;
}
// atalho usado fora da mochila (o client/main.lua avisa): mostra a fila um instante
function atalho(d) {
  const box = $('#hud-atalhos'), n = Number(d && d.slot) || 0;
  if (!ultimoAtalho.some(Boolean)) return;
  box.innerHTML = Array.from({ length: N_AT }, (_, i) => {
    const a = ultimoAtalho[i];
    return `<div class="${i + 1 === n && a ? 'usou' : ''}"><kbd class="pa-kbd">${i + 1}</kbd>${a ? imgArte(a.item).replace('class="arte"', '') : ''}</div>`;
  }).join('');
  piscar(box, 'mostra', 1750);
}

// ---------- banco ----------
let aba = 'depositar', bancoAnt = null;
const nomesAba = { depositar: 'Depositar', sacar: 'Sacar', transferir: 'Transferir' };
function fioAba() {
  const b = $('.abas button.ativo'), fio = $('.abas .fio');
  if (!b || !b.offsetWidth) return;
  fio.style.transform = `translateX(${b.offsetLeft}px)`;
  fio.style.width = b.offsetWidth - 0.04 * rem() + 'px';
}
function banco(d) {
  const novo = abrirTela($('#banco'));
  if (novo) {
    bancoAnt = null;
    $('#banco-saldo')._v = undefined;
    setTimeout(() => $('#banco-form input[name="valor"]').focus({ preventScroll: true }), 60);
  }
  $('#banco-agencia').textContent = d.agencia;
  $('#banco-conta').textContent = 'Conta nº ' + d.conta;
  const nBanco = Math.floor(Number(d.banco) || 0), nCart = Math.floor(Number(d.carteira) || 0);
  contar($('#banco-saldo'), nBanco, (v) => Math.round(v).toLocaleString('pt-BR'), 800);
  contar($('#banco-carteira'), nCart, dinheiro, 800);
  if (bancoAnt && bancoAnt.banco !== nBanco) piscar($('#banco .saldo'), 'troca', 720);
  const ex = $('#banco-extrato'), linhas = d.extrato || [];
  const chave = (e) => `${e.quando}|${e.valor}|${e.detalhe}`;
  const velhas = new Set(bancoAnt ? bancoAnt.chaves : []);
  ex.innerHTML = linhas.length ? '' : '<li class="vazio">Sem movimentações ainda.</li>';
  linhas.forEach((e, i) => {
    const li = document.createElement('li');
    const data = new Date(e.quando * 1000).toLocaleString('pt-BR', { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' });
    li.style.setProperty('--n', i);
    if (bancoAnt) li.style.animation = 'none';
    if (bancoAnt && !velhas.has(chave(e))) { li.style.animation = ''; li.className = 'novo'; }
    li.innerHTML = `<div class="d">${esc(e.detalhe)}<small>${data}</small></div><span class="v ${e.valor > 0 ? 'mais' : ''}">${e.valor > 0 ? '+' : '-'} ${dinheiro(Math.abs(e.valor))}</span>`;
    ex.appendChild(li);
  });
  bancoAnt = { banco: nBanco, carteira: nCart, chaves: linhas.map(chave) };
  requestAnimationFrame(fioAba);
}
$$('.abas button').forEach((b) => b.onclick = () => {
  aba = b.dataset.aba;
  $$('.abas button').forEach((x) => x.classList.toggle('ativo', x === b));
  mostrar($('#banco-conta-campo'), aba === 'transferir');
  $('#banco-ok').textContent = nomesAba[aba];
  piscar($('#banco-form .botao'), 'vira', 400);
  fioAba();
});
$('#banco-rapido').addEventListener('click', (e) => {
  const v = e.target.closest('button')?.dataset.v, campo = $('#banco-form input[name="valor"]');
  if (!v) return;
  const teto = bancoAnt ? (aba === 'depositar' ? bancoAnt.carteira : bancoAnt.banco) : Infinity;
  campo.value = Math.max(0, Math.min(teto, v === 'tudo' ? teto : (Number(campo.value) || 0) + Number(v))) || '';
  campo.focus({ preventScroll: true });
});
$('#banco-form').onsubmit = (e) => {
  e.preventDefault();
  const f = new FormData(e.target);
  const valor = Number(f.get('valor'));
  if (aba === 'transferir') enviar('banco_transferir', { conta: Number(f.get('conta')), valor });
  else enviar('banco_' + aba, { valor });
  e.target.reset();
};

// ---------- teclado (o jogo manda as teclas para a página: Tab, setas, Enter, Esc) ----------
function telaAberta() {
  return ['#personagens', '#inventario', '#banco'].map((q) => $(q)).find((el) => !el.classList.contains('oculto') && !el.classList.contains('sai'));
}
function focaveis(tela) {
  return [...tela.querySelectorAll('li[tabindex], input:not(.oculto input), button')]
    .filter((el) => el.offsetParent !== null && !el.disabled && getComputedStyle(el).pointerEvents !== 'none');
}
function mover(passo) {
  const tela = telaAberta();
  if (!tela) return;
  const l = focaveis(tela);
  if (!l.length) return;
  const i = l.indexOf(document.activeElement);
  l[(i + passo + l.length) % l.length].focus({ preventScroll: true });
}
window.addEventListener('keydown', (e) => {
  const el = document.activeElement, tela = telaAberta();
  if (tela && tela.id === 'inventario' && teclaInv(e)) { e.preventDefault(); return; }
  if (e.key === 'Escape') {
    if (!tela || tela.id !== 'personagens') enviar('fechar');
  } else if (e.key === 'Tab') {
    e.preventDefault();
    mover(e.shiftKey ? -1 : 1);
  } else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault();
    mover(e.key === 'ArrowDown' ? 1 : -1);
  } else if (e.key === 'Enter' && el && (el.tagName === 'LI' || (el.tagName === 'BUTTON' && !e.isTrusted))) {
    e.preventDefault();
    el.click(); // Enter num personagem entra; Enter vindo do jogo não "clica" botão sozinho
  }
});
window.addEventListener('resize', fioAba);

const acoes = {
  hud, notify: nota, anuncio, dica, personagens, inventario, banco, atalho,
  identidade: (d) => { persUltimo = ''; ident = d || null; if (d && d.id) trocarPersonagem(d.id); fecharTela('personagens'); },
  fechar: (_, m) => fecharTela(m.tela),
};
window.addEventListener('message', (e) => {
  const m = e.data || {};
  const f = acoes[m.tipo];
  if (f) f(m.dados, m);
});
