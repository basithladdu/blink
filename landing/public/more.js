// The speed race, the feature request form, and the way to the install steps after a download.
(() => {
  const $ = id => document.getElementById(id);
  const calm = matchMedia('(prefers-reduced-motion: reduce)');

  // The measured times, ten times slower, and what each of them is doing meanwhile.
  const run = $('run'), race = $('race'), tale = $('tale'), SLOW = 10, end = tale.textContent;
  const lines = [
    [0, 'They are off! The Snipping Tool is still tying its shoes.'],
    [68, 'Blink has finished. The Snipping Tool went back for its scissors.'],
    [230, 'Blink is making tea. The Snipping Tool is asking for directions.'],
    [390, 'Blink has poured the tea. The Snipping Tool can smell it from here.'],
    [530, end],
  ];
  let later = [];
  // Every dot walks in from 0 and takes its own measured time, ten times slower.
  const dots = () => document.querySelectorAll('.dots circle').forEach(c => {
    const ms = +c.getAttribute('cx');
    c.animate([{ translate: `-${ms}px` }, { translate: '0px' }], { duration: ms * SLOW, easing: 'linear' });
  });
  const go = () => {
    later.forEach(clearTimeout);
    later = lines.map(([ms, line]) => setTimeout(() => { tale.textContent = line; }, ms * SLOW));
    [['.fast', 68], ['.slow', 530]].forEach(([bar, ms]) => {
      const i = race.querySelector(bar), who = i.nextElementSibling, b = who.nextElementSibling;
      const time = { duration: ms * SLOW, easing: 'linear' };
      i.animate([{ transform: 'scaleX(0)' }, { transform: 'none' }], time);
      who.animate([{ translate: `-${i.offsetWidth}px` }, { translate: '0px' }], time);
      who.animate([{ rotate: '-9deg' }, { rotate: '9deg' }], { duration: 170, iterations: ms * SLOW / 170, direction: 'alternate' });
      b.animate([{ opacity: 0 }, { opacity: 0, offset: .97 }, { opacity: 1 }], { duration: ms * SLOW });
    });
  };
  if (!calm.matches && race.animate) {
    run.hidden = false; const first = new IntersectionObserver((e, o) => { if (e[0].isIntersecting) { o.disconnect(); dots(); } }, { threshold: .6 });
    first.observe(document.querySelector('.tries'));
    run.addEventListener('click', () => { first.disconnect(); go(); dots(); });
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
