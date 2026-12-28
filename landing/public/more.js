// The speed race, the feature request form, and the way to the install steps after a download.
(() => {
  const $ = id => document.getElementById(id);
  const calm = matchMedia('(prefers-reduced-motion: reduce)');

  // The measured times, five times slower.
  const run = $('run'), race = $('race');
  const go = () => [['.fast', 68], ['.slow', 530]].forEach(([bar, ms]) => {
    const i = race.querySelector(bar), b = i.nextElementSibling;
    i.animate([{ transform: 'scaleX(0)' }, { transform: 'none' }], { duration: ms * 5, easing: 'linear' });
    b.animate([{ opacity: 0 }, { opacity: 0, offset: .97 }, { opacity: 1 }], { duration: ms * 5 });
  });
  if (!calm.matches && race.animate) {
    run.hidden = false; run.addEventListener('click', go);
    new IntersectionObserver((e, o) => { if (e[0].isIntersecting) { o.disconnect(); go(); } }, { threshold: 1 }).observe(race);
  } else run.parentElement.hidden = true;

  // The file is on its way: show what to press next.
  document.querySelector('.first').addEventListener('click', () => setTimeout(() => $('install').scrollIntoView(), 600));

  const form = $('wish'), say = $('wish-say'), send = form.querySelector('button');
  form.addEventListener('submit', async e => {
    e.preventDefault();
    if (send.disabled) return;
    send.disabled = true; say.textContent = 'Sending…';
    let r = 0;
    try {
      r = (await fetch('/api/wish', {
        method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify(Object.fromEntries(new FormData(form))), signal: AbortSignal.timeout(15000),
      })).status;
    } catch { /* no connection */ }
    send.disabled = false;
    if (r === 201) { form.reset(); say.textContent = 'I got it. Thank you!'; }
    else say.textContent = r === 429 ? 'That is a lot at once. Try again in a minute.'
      : r === 400 ? 'Write a little more, so I know what you need.'
      : 'It did not send. Your words are still here, so please try again.';
  });
})();
