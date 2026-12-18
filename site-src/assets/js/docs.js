/* multiSIX docs: copy buttons, heading anchors, sidebar toggle, "on this page" highlight, search. */
(function () {
  'use strict';
  var $ = function (s, r) { return (r || document).querySelector(s); };
  var $$ = function (s, r) { return Array.prototype.slice.call((r || document).querySelectorAll(s)); };

  /* copy buttons */
  $$('.hl').forEach(function (box) {
    var pre = $('pre', box);
    if (!pre) return;
    var b = document.createElement('button');
    b.type = 'button'; b.className = 'copy'; b.textContent = 'Copy';
    b.addEventListener('click', function () {
      var text = pre.innerText.replace(/\n$/, '');
      var done = function () { b.textContent = 'Copied'; b.classList.add('done'); setTimeout(function () { b.textContent = 'Copy'; b.classList.remove('done'); }, 1600); };
      if (navigator.clipboard && navigator.clipboard.writeText) navigator.clipboard.writeText(text).then(done, function () {});
      else { var t = document.createElement('textarea'); t.value = text; document.body.appendChild(t); t.select(); try { document.execCommand('copy'); done(); } catch (e) {} t.remove(); }
    });
    box.appendChild(b);
  });

  /* heading anchors */
  $$('.prose h2[id], .prose h3[id]').forEach(function (h) {
    var a = document.createElement('a');
    a.className = 'anchor'; a.href = '#' + h.id; a.textContent = '#'; a.setAttribute('aria-label', 'Link to this section');
    h.appendChild(a);
  });

  /* sidebar on small screens */
  var tg = $('.sb-toggle'), sb = $('#sidebar');
  if (tg) tg.addEventListener('click', function () {
    var open = !sb.classList.contains('open');
    sb.classList.toggle('open', open);
    tg.setAttribute('aria-expanded', open ? 'true' : 'false');
  });
  var cur = $('.sidebar a[aria-current]');
  if (cur && cur.scrollIntoView) { var r = cur.getBoundingClientRect(); if (r.bottom > window.innerHeight - 40) cur.scrollIntoView({ block: 'center' }); }

  /* on this page */
  var links = $$('.toc a');
  if (links.length && 'IntersectionObserver' in window) {
    var map = {}, visible = {};
    links.forEach(function (a) { map[a.getAttribute('href').slice(1)] = a; });
    var heads = $$('.prose h2[id], .prose h3[id]');
    var io = new IntersectionObserver(function (es) {
      es.forEach(function (e) { visible[e.target.id] = e.isIntersecting; });
      var first = null;
      for (var i = 0; i < heads.length; i++) if (visible[heads[i].id]) { first = heads[i].id; break; }
      if (first) links.forEach(function (a) { a.classList.toggle('on', a === map[first]); });
    }, { rootMargin: '-70px 0px -65% 0px' });
    heads.forEach(function (h) { io.observe(h); });
  }

  /* search */
  var q = $('#q'), box = $('#results'), idx = null, sel = -1, items = [];
  function load() {
    if (idx) return Promise.resolve(idx);
    return fetch('/assets/docs-search.json').then(function (r) { return r.json(); }).then(function (j) { idx = j; return j; });
  }
  function esc(s) { return s.replace(/[&<>"]/g, function (c) { return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]; }); }
  function mark(s, terms) {
    var out = esc(s);
    terms.forEach(function (t) { if (t.length > 1) out = out.replace(new RegExp('(' + t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + ')', 'ig'), '<mark>$1</mark>'); });
    return out;
  }
  function snippet(x, terms) {
    var lx = x.toLowerCase(), at = -1;
    for (var i = 0; i < terms.length; i++) { at = lx.indexOf(terms[i]); if (at >= 0) break; }
    if (at < 0) return x.slice(0, 120) + '…';
    var s = Math.max(0, at - 50);
    return (s ? '…' : '') + x.slice(s, s + 140) + '…';
  }
  function search(v) {
    var terms = v.toLowerCase().split(/\s+/).filter(Boolean);
    if (!terms.length) return [];
    var res = [];
    idx.forEach(function (p) {
      var title = p.t.toLowerCase(), text = p.x.toLowerCase();
      // page hit
      var score = 0, ok = true;
      terms.forEach(function (t) {
        var s = 0;
        if (title.indexOf(t) >= 0) s += 10;
        if (p.h.some(function (h) { return h.t.toLowerCase().indexOf(t) >= 0; })) s += 4;
        if (text.indexOf(t) >= 0) s += 1 + Math.min(3, text.split(t).length - 1) * 0.3;
        if (!s) ok = false;
        score += s;
      });
      if (ok) res.push({ url: p.s, title: p.t, sub: snippet(p.x, terms), score: score });
      // heading hits
      p.h.forEach(function (h) {
        var ht = h.t.toLowerCase();
        if (terms.every(function (t) { return ht.indexOf(t) >= 0; }))
          res.push({ url: p.s + '#' + h.id, title: h.t, sub: p.t, score: score + 6 });
      });
    });
    res.sort(function (a, b) { return b.score - a.score; });
    return res.slice(0, 12).map(function (r) { r.terms = terms; return r; });
  }
  function render(v) {
    items = search(v); sel = items.length ? 0 : -1;
    if (!v.trim()) { box.hidden = true; q.setAttribute('aria-expanded', 'false'); return; }
    box.innerHTML = items.length ? items.map(function (r, i) {
      return '<a role="option" id="r' + i + '" href="' + r.url + '"' + (i === sel ? ' aria-selected="true"' : '') + '><b>' + mark(r.title, r.terms) + '</b><small>' + mark(r.sub, r.terms) + '</small></a>';
    }).join('') : '<p class="none">No results for “' + esc(v) + '”.</p>';
    box.hidden = false; q.setAttribute('aria-expanded', 'true');
  }
  function move(d) {
    var as = $$('a', box); if (!as.length) return;
    sel = (sel + d + as.length) % as.length;
    as.forEach(function (a, i) { a.setAttribute('aria-selected', i === sel ? 'true' : 'false'); });
    as[sel].scrollIntoView({ block: 'nearest' });
  }
  if (q) {
    q.addEventListener('focus', load);
    q.addEventListener('input', function () { load().then(function () { render(q.value); }); });
    q.addEventListener('keydown', function (e) {
      if (e.key === 'ArrowDown') { e.preventDefault(); move(1); }
      else if (e.key === 'ArrowUp') { e.preventDefault(); move(-1); }
      else if (e.key === 'Enter') { var a = $$('a', box)[sel]; if (a) { e.preventDefault(); location.href = a.getAttribute('href'); } }
      else if (e.key === 'Escape') { q.value = ''; box.hidden = true; q.blur(); }
    });
    document.addEventListener('click', function (e) { if (!e.target.closest('.search')) box.hidden = true; });
    document.addEventListener('keydown', function (e) {
      if ((e.key === '/' || (e.key === 'k' && (e.metaKey || e.ctrlKey))) && document.activeElement !== q && !/input|textarea/i.test(document.activeElement.tagName)) {
        e.preventDefault(); q.focus();
      }
    });
  }
})();
