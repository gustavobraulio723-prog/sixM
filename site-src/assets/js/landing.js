/* multiSIX landing — scroll storytelling (GSAP + ScrollTrigger + Lenis), logo drawing, 3D emblem. */
(function () {
  'use strict';
  var doc = document.documentElement;
  var reduced = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
  var $ = function (s, r) { return (r || document).querySelector(s); };
  var $$ = function (s, r) { return Array.prototype.slice.call((r || document).querySelectorAll(s)); };

  /* ---------- Lua highlighter (editor) ---------- */
  var KW = /^(function|end|local|if|then|else|elseif|for|in|do|while|return|true|false|nil|and|or|not|repeat|until|break)$/;
  function esc(s) { return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;'); }
  function hlLua(src) {
    var re = /(--[^\n]*)|('(?:[^'\\\n]|\\.)*'|"(?:[^"\\\n]|\\.)*")|(\b\d+(?:\.\d+)?\b)|([A-Za-z_][A-Za-z0-9_]*)(\s*\()?|([\s\S])/g;
    var out = '', m;
    while ((m = re.exec(src))) {
      if (m[1]) out += '<span class="t-c">' + esc(m[1]) + '</span>';
      else if (m[2]) out += '<span class="t-s">' + esc(m[2]) + '</span>';
      else if (m[3]) out += '<span class="t-n">' + m[3] + '</span>';
      else if (m[4]) {
        if (KW.test(m[4])) out += '<span class="t-k">' + m[4] + '</span>' + (m[5] || '');
        else if (m[5]) out += '<span class="t-f">' + m[4] + '</span>' + m[5];
        else if (m[4] === 'source') out += '<span class="t-g">' + m[4] + '</span>';
        else out += m[4];
      } else out += esc(m[6]);
    }
    return out.split('\n').map(function (l) { return '<span class="ln">' + (l || ' ') + '</span>'; }).join('');
  }
  $$('.code code').forEach(function (c) { c.innerHTML = hlLua(c.textContent); });

  /* ---------- editor tabs ---------- */
  var tabs = $$('.editor-tabs button'), panes = $$('.code'), userPicked = false;
  function showTab(i) {
    tabs.forEach(function (t, k) { t.setAttribute('aria-selected', k === i ? 'true' : 'false'); });
    panes.forEach(function (p, k) { p.classList.toggle('on', k === i); });
  }
  tabs.forEach(function (t, i) { t.addEventListener('click', function () { userPicked = true; showTab(i); }); });

  /* ---------- menu ---------- */
  var burger = $('.burger'), menu = $('#menu');
  function setMenu(open) {
    burger.setAttribute('aria-expanded', open ? 'true' : 'false');
    burger.setAttribute('aria-label', open ? 'Close menu' : 'Open menu');
    menu.hidden = !open;
    document.body.style.overflow = open ? 'hidden' : '';
  }
  burger.addEventListener('click', function () { setMenu(menu.hidden); });
  $$('#menu a').forEach(function (a) { a.addEventListener('click', function () { setMenu(false); }); });
  document.addEventListener('keydown', function (e) { if (e.key === 'Escape' && !menu.hidden) setMenu(false); });

  /* ---------- card spotlight ---------- */
  $$('.card').forEach(function (c) {
    c.addEventListener('pointermove', function (e) {
      var r = c.getBoundingClientRect();
      c.style.setProperty('--mx', (e.clientX - r.left) + 'px');
      c.style.setProperty('--my', (e.clientY - r.top) + 'px');
    });
  });

  /* ---------- nav state ---------- */
  var nav = $('#nav');
  var bar = $('.progress i');
  // scroll handler only writes; the page height is measured on resize / ScrollTrigger refresh (no layout reads per frame)
  var maxScroll = 1, navOn = null, ticking = false;
  function measure() { maxScroll = Math.max(1, document.documentElement.scrollHeight - window.innerHeight); }
  function onScrollBasic() {
    ticking = false;
    var y = window.scrollY || 0, on = y > 40;
    if (on !== navOn) { navOn = on; nav.classList.toggle('scrolled', on); }
    if (bar) bar.style.transform = 'scaleX(' + Math.min(1, y / maxScroll) + ')';
  }
  window.addEventListener('scroll', function () { if (!ticking) { ticking = true; requestAnimationFrame(onScrollBasic); } }, { passive: true });
  window.addEventListener('resize', measure);
  window.addEventListener('load', measure);
  measure();
  onScrollBasic();

  /* ---------- 3D emblem (lazy) ---------- */
  var gl = $('#gl'), emblem = null, heroP = 0, dlP = -1, footVis = 1, tabHidden = false;
  function glOK() {
    try { var c = document.createElement('canvas'); return !!(window.WebGLRenderingContext && (c.getContext('webgl2') || c.getContext('webgl'))); }
    catch (e) { return false; }
  }
  function updateGL() {
    if (!emblem) return;
    var narrow = window.innerWidth < 860;
    var vis = Math.max(1 - heroP * 1.25, dlP >= 0 ? Math.min(1, dlP * 2.2) * (narrow ? 0.3 : 1) : 0);
    vis *= footVis; // fades out as the footer comes up, so the emblem is never cut by it
    gl.style.opacity = vis.toFixed(3);
    emblem.setActive(vis > 0.01 && !tabHidden); // no WebGL frames when invisible or the tab is hidden
    emblem.setProgress(dlP >= 0 && heroP >= 0.99 ? 1 - Math.min(1, dlP * 1.6) * 0.85 : heroP);
  }
  function loadEmblem() {
    if (!glOK()) return;
    import('/assets/js/emblem.js').then(function (m) {
      emblem = m.mountEmblem(gl, { reduced: reduced });
      gl.classList.add('ready');
      setTimeout(function () { gl.style.transition = 'none'; updateGL(); }, 1300);
      if (!reduced) {
        window.addEventListener('pointermove', function (e) {
          emblem.setPointer(e.clientX / window.innerWidth * 2 - 1, e.clientY / window.innerHeight * 2 - 1);
        }, { passive: true });
      }
      updateGL();
    }).catch(function () { /* no 3D: the page still works */ });
  }
  document.addEventListener('visibilitychange', function () { tabHidden = document.hidden; updateGL(); });
  if ('requestIdleCallback' in window) requestIdleCallback(loadEmblem, { timeout: 1200 });
  else setTimeout(loadEmblem, 400);

  /* ---------- without GSAP (or reduced motion): show everything, no pins ---------- */
  var G = window.gsap, ST = window.ScrollTrigger;
  if (!G || !ST || reduced) {
    doc.classList.remove('js');
    doc.classList.add('no-pin');
    $$('.m-bar i').forEach(function (i) { i.style.transform = 'scaleX(.64)'; });
    var pct = $('.m-pct'); if (pct) pct.textContent = '64';
    return;
  }
  G.registerPlugin(ST);

  /* ---------- smooth scroll ---------- */
  var lenis = null;
  if (window.Lenis && !('ontouchstart' in window && window.innerWidth < 900)) {
    lenis = new window.Lenis({ lerp: 0.1, wheelMultiplier: 1 });
    lenis.on('scroll', ST.update);
    G.ticker.add(function (t) { lenis.raf(t * 1000); });
    G.ticker.lagSmoothing(0);
  }
  $$('a[href^="#"]').forEach(function (a) {
    a.addEventListener('click', function (e) {
      var id = a.getAttribute('href');
      var t = id.length > 1 && document.querySelector(id);
      if (!t) return;
      e.preventDefault();
      if (lenis) lenis.scrollTo(t, { offset: 0, duration: 1.4 });
      else t.scrollIntoView({ behavior: 'smooth' });
      history.replaceState(null, '', id);
    });
  });

  /* ---------- hero intro: the logo draws itself ---------- */
  var line = $('.lg-multi-line'), fill = $('.lg-multi-fill'), wipe = $('.wipe'), sheen = $('.lg-sheen');
  var len = document.getElementById('d-multi').getTotalLength();
  G.set(line, { strokeDasharray: len, strokeDashoffset: len });
  G.set(wipe, { attr: { y: 90 } });
  var intro = G.timeline({ delay: 0.25 });
  intro
    .to(line, { strokeDashoffset: 0, duration: 2.3, ease: 'power2.inOut' })
    .to(fill, { opacity: 1, duration: 0.9, ease: 'power2.out' }, 1.55)
    .to(line, { opacity: 0, duration: 0.8 }, 1.9)
    .to(wipe, { attr: { y: -200 }, duration: 0.95, ease: 'expo.out' }, 1.75)
    .fromTo(sheen, { x: 0 }, { x: 1141, duration: 1.3, ease: 'power2.inOut' }, 2.35)
    .to('.hero .rv', { opacity: 1, y: 0, duration: 1, ease: 'expo.out', stagger: 0.09 }, 0.7); // text early: it is the LCP element
  // the sheen keeps passing now and then, like on the launcher logo
  G.fromTo(sheen, { x: 0 }, { x: 1141, duration: 1.4, ease: 'power2.inOut', repeat: -1, repeatDelay: 5.5, delay: 5, immediateRender: false });

  /* hero scroll-out */
  G.to('.hero-in', {
    y: -90, opacity: 0, scale: 0.94, transformOrigin: '0% 50%', ease: 'none',
    scrollTrigger: { trigger: '.hero', start: 'top top', end: 'bottom top', scrub: true }
  });
  G.to('.hero-foot', { opacity: 0, ease: 'none', scrollTrigger: { trigger: '.hero', start: 'top top', end: '30% top', scrub: true } });
  ST.create({ trigger: '.hero', start: 'top top', end: 'bottom top', onUpdate: function (s) { heroP = s.progress; updateGL(); } });
  ST.create({
    trigger: '.download', start: 'top bottom', end: 'max',
    onUpdate: function (s) { dlP = s.progress; updateGL(); },
    onLeaveBack: function () { dlP = -1; updateGL(); }
  });
  ST.create({ trigger: '.foot', start: 'top 94%', end: 'top 72%', onUpdate: function (s) { footVis = 1 - s.progress; updateGL(); } });
  ST.addEventListener('refresh', measure);

  /* ---------- signature: the logo draws itself as you scroll ---------- */
  (function () {
    var sl = $('.s-multi-line'), sf = $('.s-multi-fill'), sw = $('.s-wipe');
    var L = document.getElementById('d-multi').getTotalLength();
    G.set(sl, { strokeDasharray: L, strokeDashoffset: L });
    G.set(sw, { attr: { y: 90 } });
    G.timeline({ scrollTrigger: { trigger: '.sign', start: 'top top', end: '+=160%', pin: true, scrub: 0.8, anticipatePin: 1 } })
      .to(sl, { strokeDashoffset: 0, duration: 1.6, ease: 'none' })
      .to(sf, { opacity: 1, duration: 0.45 }, 1.35)
      .to(sl, { opacity: 0, duration: 0.3 }, 1.6)
      .to(sw, { attr: { y: -200 }, duration: 0.5, ease: 'power2.out' }, 1.55)
      .from('.sign-tx', { opacity: 0, y: 24, duration: 0.4 }, 1.8);
  })();

  /* ---------- manifesto: words light up as you read ---------- */
  var mf = $('[data-words]');
  (function split(el) {
    Array.prototype.slice.call(el.childNodes).forEach(function (n) {
      if (n.nodeType === 3) {
        var frag = document.createDocumentFragment();
        n.textContent.split(/(\s+)/).forEach(function (part) {
          if (!part) return;
          if (/^\s+$/.test(part)) frag.appendChild(document.createTextNode(part));
          else { var s = document.createElement('span'); s.className = 'w'; s.textContent = part; frag.appendChild(s); }
        });
        el.replaceChild(frag, n);
      } else if (n.nodeType === 1) split(n);
    });
  })(mf);
  G.to($$('.w', mf), {
    opacity: 1, stagger: 0.12, ease: 'none',
    scrollTrigger: { trigger: '.manifesto', start: 'top 75%', end: 'bottom 60%', scrub: 0.6 }
  });

  /* ---------- section titles: lines rise out of a mask ---------- */
  $$('[data-lines]').forEach(function (h) {
    var spans = $$(':scope > span', h);
    spans.forEach(function (s) {
      var inner = document.createElement('span');
      inner.style.display = 'block';
      inner.innerHTML = s.innerHTML;
      s.innerHTML = '';
      s.appendChild(inner);
      s.style.overflow = 'hidden';
      s.style.paddingRight = '.1em';
      s.style.marginRight = '-.1em';
    });
    G.from(spans.map(function (s) { return s.firstChild; }), {
      yPercent: 105, duration: 1.1, ease: 'expo.out', stagger: 0.08,
      scrollTrigger: { trigger: h, start: 'top 85%' }
    });
  });
  $$('.sec-lede, .eyebrow, .ticks li, .apis span, .faq details, .download-cta, .download-req').forEach(function (el) {
    if (el.closest('.hero')) return;
    G.from(el, { opacity: 0, y: 26, duration: 1, ease: 'expo.out', scrollTrigger: { trigger: el, start: 'top 90%' } });
  });
  G.from('.download .display > span', { yPercent: 40, opacity: 0, duration: 1.2, ease: 'expo.out', stagger: 0.1, scrollTrigger: { trigger: '.download', start: 'top 70%' } });

  /* ---------- cards ---------- */
  G.from('.card', { opacity: 0, y: 50, duration: 1, ease: 'expo.out', stagger: { each: 0.07, grid: 'auto' }, scrollTrigger: { trigger: '.cards', start: 'top 82%' } });

  /* ---------- numbers ---------- */
  $$('[data-count]').forEach(function (b) {
    var to = +b.getAttribute('data-count'), o = { v: 0 };
    b.textContent = '0';
    if (!to) return;
    G.to(o, {
      v: to, duration: 1.8, ease: 'power3.out',
      scrollTrigger: { trigger: b, start: 'top 88%' },
      onUpdate: function () { b.textContent = Math.round(o.v); }
    });
  });

  /* ---------- band follows the scroll ---------- */
  G.fromTo('.band-in', { xPercent: 0 }, { xPercent: -50, ease: 'none', scrollTrigger: { trigger: '.band', start: 'top bottom', end: 'bottom top', scrub: 0.4 } });

  /* ---------- parallax photos ---------- */
  [['.host-photo', 12], ['.community-img', 14]].forEach(function (p) {
    G.fromTo(p[0], { yPercent: -p[1] / 2 }, { yPercent: p[1] / 2, ease: 'none', scrollTrigger: { trigger: $(p[0]).parentNode, start: 'top bottom', end: 'bottom top', scrub: true } });
  });
  G.fromTo('.community-img img', { scale: 1.18 }, { scale: 1, ease: 'none', scrollTrigger: { trigger: '.community', start: 'top bottom', end: 'center center', scrub: true } });

  /* ---------- terminal types itself ---------- */
  var term = $('[data-type]');
  var termLines = term.textContent.split('\n');
  term.innerHTML = '<span class="caret"></span>';
  ST.create({
    trigger: '.term', start: 'top 80%', once: true,
    onEnter: function () {
      var li = 0, ci = 0, html = '';
      (function tick() {
        if (li >= termLines.length) { term.innerHTML = html + '<span class="caret"></span>'; return; }
        var l = termLines[li];
        ci++;
        var shown = l.slice(0, ci);
        var pre = shown.charAt(0) === '$' || shown.charAt(0) === '>' ? '<span class="pr">' + esc(shown.charAt(0)) + '</span>' + esc(shown.slice(1)) : esc(shown);
        term.innerHTML = html + pre + '<span class="caret"></span>';
        if (ci >= l.length) {
          html += pre + '\n'; li++; ci = 0;
          setTimeout(tick, 380);
        } else setTimeout(tick, 26 + Math.random() * 40);
      })();
    }
  });

  /* ---------- responsive pinned pieces ---------- */
  var mm = G.matchMedia();

  // horizontal "modes" gallery (all sizes)
  mm.add('(min-width: 1px)', function () {
    var track = $('.modes-track');
    var dist = function () { return track.scrollWidth - window.innerWidth; };
    var tween = G.to(track, {
      x: function () { return -dist(); }, ease: 'none',
      scrollTrigger: { trigger: '.modes', start: 'top top', end: function () { return '+=' + Math.round(dist() * 0.55); }, pin: true, pinType: lenis ? 'transform' : 'fixed', scrub: 0.6, invalidateOnRefresh: true, anticipatePin: 1,
        onUpdate: function (s) { var b = $('.modes-prog i'); if (b) b.style.transform = 'scaleX(' + s.progress.toFixed(3) + ')'; } }
    });
    $$('.mode').forEach(function (m) {
      G.fromTo($('.mode-img', m), { xPercent: -7 }, { xPercent: 7, ease: 'none', scrollTrigger: { trigger: m, containerAnimation: tween, start: 'left right', end: 'right left', scrub: true } });
      G.from($('h2', m), { xPercent: 18, opacity: 0, ease: 'power2.out', scrollTrigger: { trigger: m, containerAnimation: tween, start: 'left 70%', end: 'left 15%', scrub: true } });
      G.from($('p', m), { y: 30, opacity: 0, ease: 'power2.out', scrollTrigger: { trigger: m, containerAnimation: tween, start: 'left 45%', end: 'left 5%', scrub: true } });
    });
  });

  // how it works: pinned on wide screens, auto-play on small ones
  var steps = $$('.step'), screens = $$('.screen'), howBar = $('.how-bar i');
  var mBar0 = $('.s0 .m-bar i'), mBar2 = $('.s2 .m-bar i'), pct = $('.m-pct');
  function setStep(i, local) {
    steps.forEach(function (s, k) { s.classList.toggle('is-on', k === i); });
    screens.forEach(function (s, k) { s.classList.toggle('on', k === i); });
    if (i === 0) { mBar0.style.transform = 'scaleX(' + local + ')'; pct.textContent = Math.round(local * 100); }
    if (i === 2) mBar2.style.transform = 'scaleX(' + local + ')';
    var rows = $$('.s1 .m-row');
    if (i === 1) rows.forEach(function (r, k) { r.classList.toggle('sel', k === Math.min(rows.length - 1, Math.floor(local * rows.length))); });
  }
  mm.add('(min-width: 861px)', function () {
    ST.create({
      trigger: '.how-in', start: 'top top', end: '+=220%', pin: true, scrub: true, anticipatePin: 1,
      onUpdate: function (s) {
        var p = s.progress, i = Math.min(2, Math.floor(p * 3)), local = Math.min(1, (p * 3) - i);
        howBar.style.transform = 'scaleX(' + p + ')';
        setStep(i, local);
      }
    });
  });
  mm.add('(max-width: 860px)', function () {
    var i = 0, local = 0, timer = null;
    function run() {
      timer = setInterval(function () {
        local += 0.04;
        if (local >= 1) { local = 0; i = (i + 1) % 3; }
        setStep(i, local);
        howBar.style.transform = 'scaleX(' + ((i + local) / 3) + ')';
      }, 90);
    }
    var t = ST.create({ trigger: '.how', start: 'top 80%', end: 'bottom 20%', onToggle: function (s) { clearInterval(timer); if (s.isActive) run(); } });
    return function () { clearInterval(timer); t.kill(); };
  });

  // editor tabs follow the scroll until the reader picks one
  ST.create({
    trigger: '.dev', start: 'top 60%', end: 'bottom 70%',
    onUpdate: function (s) { if (!userPicked) showTab(Math.min(2, Math.floor(s.progress * 3))); }
  });

  /* ---------- nav: current section ---------- */
  $$('.nav-links a[href^="#"]').forEach(function (a) {
    var sec = $(a.getAttribute('href'));
    if (!sec) return;
    ST.create({ trigger: sec, start: 'top 50%', end: 'bottom 50%', onToggle: function (s) { a.classList.toggle('on', s.isActive); } });
  });

  /* ---------- magnetic buttons (mouse only) ---------- */
  if (window.matchMedia('(hover: hover) and (pointer: fine)').matches) {
    $$('.btn-gold, .btn-ghost').forEach(function (b) {
      var xTo = G.quickTo(b, 'x', { duration: 0.5, ease: 'power3' }), yTo = G.quickTo(b, 'y', { duration: 0.5, ease: 'power3' });
      b.addEventListener('pointermove', function (e) {
        var r = b.getBoundingClientRect();
        xTo((e.clientX - r.left - r.width / 2) * 0.18);
        yTo((e.clientY - r.top - r.height / 2) * 0.3);
      });
      b.addEventListener('pointerleave', function () { xTo(0); yTo(0); });
    });
  }

  // triggers were created out of page order (pins inside matchMedia): sort them so pin spacing is applied top-down
  ST.sort();
  ST.refresh();
  if (document.fonts && document.fonts.ready) document.fonts.ready.then(function () { ST.refresh(); });
  window.addEventListener('load', function () { ST.refresh(); });
})();
