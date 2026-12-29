// One pop-up in a visit, each one once ever on a device. Never on arrival, never over a frozen
// screen, and never while the tab is hidden. Same rules as rights.wedevit.in.
(() => {
  const read = k => { try { return localStorage.getItem(k); } catch { return 'x'; } };   // storage blocked: do not ask
  const put = (k, v) => { try { localStorage.setItem(k, v); } catch { /* private window */ } };
  const ask = document.getElementById('ask'), hire = document.getElementById('hire'), safe = document.getElementById('safe'), day = new Date().toDateString();
  const support = document.getElementById('support');
  // A link to one part, such as /#support, goes straight there, without the slide down the whole page.
  let moved = false;
  for (const k of ['wheel', 'touchmove', 'keydown', 'pointerdown']) addEventListener(k, () => { moved = true; }, { once: true, passive: true });
  addEventListener('load', () => { if (!moved && location.hash) document.getElementById(location.hash.slice(1))?.scrollIntoView({ behavior: 'instant' }); });
  const met = read('blink-met');
  // First visit: the coffee. On another day: the software one.
  const next = !met ? ask : !read('blink-hired') && met !== day ? hire : null;
  const show = d => { put(d === ask ? 'blink-met' : 'blink-hired', day); d.showModal(); };
  for (const d of [ask, hire, safe]) d.addEventListener('click', e => { if (e.target === d || e.target.closest('[data-close]')) d.close(); });
  // The file is on its way: say what Windows may show, before the person meets it.
  document.querySelectorAll('a[href="/Blink-Setup.exe"]').forEach(b => b.addEventListener('click', () => { if (!safe.open) safe.showModal(); }));
  safe.addEventListener('close', () => document.getElementById('install').scrollIntoView());
  // We cannot see a payment. Someone who opens the coffee page is thanked, and never asked again here.
  document.addEventListener('click', e => {
    if (!e.target.closest('a[href*="buymeacoffee.com"]')) return;
    put('blink-met', day);
    ask.querySelector('.give').hidden = true; ask.querySelector('.thanks').hidden = false;
  });
  if (next) {
    let s = 0;
    const timer = setInterval(() => {
      if (document.hidden) return;
      s++;
      const half = scrollY > 200 && (scrollY + innerHeight) * 2 > document.documentElement.scrollHeight;
      if (next === hire ? s < 60 : s < 30 && !(s >= 10 && half)) return;
      if (document.querySelector('.frozen, dialog[open]')) return;      // busy with a screenshot
      const at = support.getBoundingClientRect();
      if (next === ask && at.top < innerHeight && at.bottom > 0) { s = 0; return; }   // the coffee button is already on screen
      clearInterval(timer);
      if (next === ask && read('blink-met')) return;   // already on the coffee page, or asked in another tab
      show(next);
    }, 1000);
  }
})();
