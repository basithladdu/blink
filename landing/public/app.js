(() => {
  const $ = id => document.getElementById(id);
  const stage = $('stage'), cv = $('c'), ctx = cv.getContext('2d');
  const size = $('size'), say = $('say'), freezeBtn = $('freeze'), done = $('done');
  const INK = '#1c1830', SUN = '#fbb518', LID = '#e88f00';
  const calm = matchMedia('(prefers-reduced-motion: reduce)');
  const DUR = 420;                       // how long one blink lasts, ms
  let W = 0, H = 0, D = 1, frozen = false, shut = 0, box = null, from = null;
  let blinkAt = performance.now() + 1600, look = { x: 0, y: 0 }, seen = true, raf = 0, lastFreeze = 0, lastBlink = -1e9;

  // How far the eyes are shut at a moment: 0 open, 1 shut
  const shutAt = t => { const p = (t - blinkAt) / DUR; return p <= 0 || p >= 1 ? 0 : Math.sin(Math.PI * p); };

  function eyes() {
    const r = Math.min(H * .36, W * .2), gap = r * 1.22;
    return [{ x: W / 2 - gap, y: H * .47, r }, { x: W / 2 + gap, y: H * .47, r }];
  }
  function face(c, s) {
    c.fillStyle = SUN; c.fillRect(0, 0, W, H);
    for (const e of eyes()) {
      c.save();
      c.beginPath(); c.arc(e.x, e.y, e.r, 0, 7); c.clip();
      c.fillStyle = '#fff'; c.fillRect(e.x - e.r, e.y - e.r, e.r * 2, e.r * 2);
      const px = e.x + look.x * e.r * .38, py = e.y + look.y * e.r * .38;
      c.fillStyle = INK; c.beginPath(); c.arc(px, py, e.r * .48, 0, 7); c.fill();
      c.fillStyle = '#fff'; c.beginPath(); c.arc(px + e.r * .16, py - e.r * .18, e.r * .13, 0, 7); c.fill();
      const lid = e.y - e.r + e.r * (.22 + 1.5 * s);
      c.fillStyle = LID; c.fillRect(e.x - e.r, e.y - e.r, e.r * 2, lid - e.y + e.r);
      c.fillStyle = INK; c.fillRect(e.x - e.r, lid, e.r * 2, e.r * .07);
      c.restore();
      c.lineWidth = e.r * .07; c.strokeStyle = INK; c.beginPath(); c.arc(e.x, e.y, e.r, 0, 7); c.stroke();
    }
    const r = eyes()[0].r;
    c.lineCap = 'round'; c.lineWidth = r * .09; c.beginPath();
    c.arc(W / 2, H * .47 + r * .92, r * .3, .25 * Math.PI, .75 * Math.PI); c.stroke();
  }
  function draw() {
    ctx.setTransform(D, 0, 0, D, 0, 0);
    face(ctx, shut);
    if (!frozen || !box) return;
    const b = box;
    ctx.fillStyle = 'rgba(28,24,48,.55)';
    ctx.beginPath(); ctx.rect(0, 0, W, H); ctx.rect(b.x, b.y, b.w, b.h); ctx.fill('evenodd');
    ctx.strokeStyle = '#fff'; ctx.lineWidth = 2; ctx.strokeRect(b.x, b.y, b.w, b.h);
    size.textContent = `${Math.round(b.w * D)} × ${Math.round(b.h * D)}`;
    size.style.left = Math.min(b.x, W - 110) + 'px';
    size.style.top = (b.y > 34 ? b.y - 32 : b.y + 6) + 'px';
  }
  function tick(t) {
    raf = 0;
    if (frozen || !seen) return;
    if (t > blinkAt + DUR) { lastBlink = blinkAt; blinkAt = t + 1300 + Math.random() * 2600; }
    shut = shutAt(t); draw(); run();
  }
  const run = () => { if (!raf && !frozen && seen) raf = requestAnimationFrame(tick); };

  function freeze(t) {
    if (frozen) return;
    frozen = true; lastFreeze = performance.now(); shut = shutAt(t);
    const e = eyes()[0], pad = e.r * 1.12;
    box = fit({ x: e.x - pad, y: e.y - pad, w: pad * 2, h: pad * 2 });
    stage.classList.add('frozen'); stage.tabIndex = 0;
    stage.setAttribute('aria-label', 'Frozen screen. Arrow keys move the box, Shift and arrows resize it, Enter copies, Escape starts again.');
    freezeBtn.hidden = true; done.hidden = false; size.hidden = false;
    const p = Math.round(shut * 100);
    // How long after the blink began the press came. Under 100 ms nobody saw it: a lucky guess.
    const took = Math.round(t - (t >= blinkAt ? blinkAt : lastBlink)), timed = took >= 100 && took < 1300;
    const you = `You took ${took} ms. The Blink app opens in 68 ms.`;
    say.textContent = p >= 90 ? `Perfect, eyes ${p}% shut. ${timed ? you : 'Now drag a box and copy.'}`
      : p >= 10 ? `Caught it, ${p}% shut. ${timed ? you : 'Now drag a box and copy.'}`
      : timed ? `Eyes open again. ${you}`
      : 'Eyes open. Copy it anyway, or try again.';
    stage.focus({ preventScroll: true }); draw();
  }
  function reset() {
    frozen = false; box = from = null; shut = 0; blinkAt = performance.now() + 900 + Math.random() * 1800;
    stage.classList.remove('frozen'); stage.tabIndex = -1; stage.setAttribute('aria-label', 'Screenshot area');
    freezeBtn.hidden = false; done.hidden = true; size.hidden = true;
    say.textContent = 'Wait for the blink, then freeze it.';
    freezeBtn.focus({ preventScroll: true }); run();
  }
  function fit(b) {
    const w = Math.min(Math.max(b.w, 8), W), h = Math.min(Math.max(b.h, 8), H);
    return { w, h, x: Math.min(Math.max(b.x, 0), W - w), y: Math.min(Math.max(b.y, 0), H - h) };
  }
  function picture() {
    const all = document.createElement('canvas'); all.width = cv.width; all.height = cv.height;
    const a = all.getContext('2d'); a.scale(D, D); face(a, shut);
    const out = document.createElement('canvas');
    out.width = Math.max(1, Math.round(box.w * D)); out.height = Math.max(1, Math.round(box.h * D));
    out.getContext('2d').drawImage(all, -Math.round(box.x * D), -Math.round(box.y * D));
    return new Promise((ok, no) => out.toBlob(b => b ? ok(b) : no(new Error('no picture')), 'image/png'));
  }
  async function copy() {
    try {
      await navigator.clipboard.write([new ClipboardItem({ 'image/png': picture() })]);
      say.textContent = 'Copied. Paste it in any chat.';
    } catch { say.textContent = 'This browser blocked copying. Press Save instead.'; }
  }
  async function save() {
    const url = URL.createObjectURL(await picture());
    const a = document.createElement('a'); a.href = url; a.download = 'blink.png'; a.click();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
    say.textContent = 'Saved as blink.png.';
  }

  freezeBtn.addEventListener('pointerdown', e => { if (e.button === 0) freeze(e.timeStamp); });
  freezeBtn.addEventListener('keydown', e => {
    if ((e.key === ' ' || e.key === 'Enter') && !e.repeat) { e.preventDefault(); freeze(e.timeStamp); }
  });
  freezeBtn.addEventListener('click', e => freeze(e.timeStamp));   // screen readers
  $('copy').addEventListener('click', copy);
  $('save').addEventListener('click', save);
  $('again').addEventListener('click', reset);

  const at = e => { const r = cv.getBoundingClientRect(); return { x: Math.min(Math.max(e.clientX - r.left, 0), W), y: Math.min(Math.max(e.clientY - r.top, 0), H) }; };
  cv.addEventListener('pointerdown', e => {
    if (!frozen || e.button) return;
    e.preventDefault(); cv.setPointerCapture(e.pointerId); from = at(e); stage.focus({ preventScroll: true });
  });
  cv.addEventListener('pointermove', e => {
    if (!from) return;
    const p = at(e), w = Math.abs(p.x - from.x), h = Math.abs(p.y - from.y);
    if (w < 8 && h < 8) return;          // a tap is not a new box
    box = fit({ x: Math.min(p.x, from.x), y: Math.min(p.y, from.y), w, h }); draw();
  });
  for (const n of ['pointerup', 'pointercancel']) cv.addEventListener(n, () => { from = null; });
  stage.addEventListener('keydown', e => {
    if (!frozen || e.target !== stage) return;
    const d = { ArrowLeft: [-10, 0], ArrowRight: [10, 0], ArrowUp: [0, -10], ArrowDown: [0, 10] }[e.key];
    if (d) {
      e.preventDefault();
      box = fit(e.shiftKey ? { ...box, w: box.w + d[0], h: box.h + d[1] } : { ...box, x: box.x + d[0], y: box.y + d[1] });
      draw();
    } else if (e.key === 'Enter' && !e.repeat && performance.now() - lastFreeze > 300) { e.preventDefault(); copy(); }
    else if (e.key === 'Escape') reset();
  });
  addEventListener('pointermove', e => {
    if (frozen || calm.matches) return;
    const r = cv.getBoundingClientRect(), x = e.clientX - r.left - W / 2, y = e.clientY - r.top - H * .47;
    const n = Math.hypot(x, y) || 1, k = Math.min(1, n / 260);
    look = { x: x / n * k, y: y / n * k };
  }, { passive: true });
  new ResizeObserver(() => {
    const ow = W, oh = H;
    W = stage.clientWidth; H = stage.clientHeight; D = Math.min(devicePixelRatio || 1, 3);
    cv.width = Math.round(W * D); cv.height = Math.round(H * D);
    if (box && ow && oh) box = fit({ x: box.x * W / ow, y: box.y * H / oh, w: box.w * W / ow, h: box.h * H / oh });
    draw(); run();
  }).observe(stage);
  new IntersectionObserver(([x]) => { seen = x.isIntersecting; run(); }).observe(stage);
})();
