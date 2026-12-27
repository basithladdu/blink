// One pop-up in a visit, each one once ever on a device. Never on arrival, never over a frozen
// screen, and never while the tab is hidden. Same rules as rights.wedevit.in.
(() => {
  const read = k => { try { return localStorage.getItem(k); } catch { return 'x'; } };   // storage blocked: do not ask
  const put = (k, v) => { try { localStorage.setItem(k, v); } catch { /* private window */ } };
  const ask = document.getElementById('ask'), hire = document.getElementById('hire'), day = new Date().toDateString();
  const met = read('blink-met'), gave = read('blink-gave');
  // First visit: the coffee. On another day, or after a coffee: the software one.
  const next = !met && !gave ? ask : !read('blink-hired') && met !== day ? hire : null;
  const show = d => { put(d === ask ? 'blink-met' : 'blink-hired', day); d.showModal(); };
  for (const d of [ask, hire]) d.addEventListener('click', e => { if (e.target === d || e.target.closest('[data-close]')) d.close(); });
  if (next) {
    let s = 0;
    const timer = setInterval(() => {
      if (document.hidden) return;
      s++;
      const half = scrollY > 200 && (scrollY + innerHeight) * 2 > document.documentElement.scrollHeight;
      if (next === hire ? s < 60 : s < 30 && !(s >= 10 && half)) return;
      if (document.querySelector('.frozen')) return;      // busy with a screenshot
      clearInterval(timer); show(next);
    }, 1000);
  }
  // We cannot see a payment. After someone opens the coffee page and comes back, say thank you and never ask again here.
  document.addEventListener('click', e => {
    if (!e.target.closest('a[href*="buymeacoffee.com"]')) return;
    const back = () => {
      if (document.hidden) return put('blink-gave', '1');
      document.removeEventListener('visibilitychange', back);
      ask.querySelector('.give').hidden = true; ask.querySelector('.thanks').hidden = false;
      if (!document.querySelector('dialog[open]')) ask.showModal();
    };
    document.addEventListener('visibilitychange', back);
  });
})();
