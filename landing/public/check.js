// Checks the date that Blink put into a picture. The picture is read here and never sent.
(() => {
  const $ = id => document.getElementById(id), box = $('box'), pick = $('pick'), say = $('say');
  const hex = b => [...new Uint8Array(b)].map(v => v.toString(16).padStart(2, '0')).join('');
  const NAME = 'Blink-Seal\0';
  // Takes the seal out of the PNG again: what is left is what was signed.
  const open = bytes => {
    const at = new DataView(bytes.buffer), rest = [bytes.subarray(0, 8)], seals = [];
    let i = 8;
    while (i + 12 <= bytes.length) {
      const size = at.getUint32(i), end = i + 12 + size;
      if (end > bytes.length) break;
      const text = size < 400 ? String.fromCharCode(...bytes.subarray(i + 4, i + 8 + size)) : '';
      if (text.startsWith('tEXt' + NAME)) seals.push(text.slice(4 + NAME.length)); else rest.push(bytes.subarray(i, end));
      i = end;
    }
    rest.push(bytes.subarray(i));
    return { seals, rest: new Blob(rest) };
  };
  const show = (kind, title, ...lines) => {
    say.className = kind; say.replaceChildren(Object.assign(document.createElement('h2'), { textContent: title }));
    for (const line of lines) say.append(Object.assign(document.createElement('p'), { textContent: line }));
    say.focus();
  };
  let last;
  async function check(file) {
    show('', 'Checking…');
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const png = [137, 80, 78, 71, 13, 10, 26, 10].every((v, i) => bytes[i] === v);
      const { seals, rest } = png ? open(bytes) : { seals: [] };
      if (seals.length !== 1) return show('no', 'There is no date to check in this file', 'Either Blink did not sign it, or an app changed the file on the way. WhatsApp does that to photos. Ask for the original file, sent as a document.');
      const [v, time, sign] = seals[0].split(' ');
      const key = await crypto.subtle.importKey('jwk', await (await fetch('/seal-key.json')).json(), { name: 'ECDSA', namedCurve: 'P-256' }, false, ['verify']);
      const print = hex(await crypto.subtle.digest('SHA-256', await rest.arrayBuffer()));
      const raw = Uint8Array.from((sign || '').match(/../g) || [], h => parseInt(h, 16));
      const good = v === '1' && await crypto.subtle.verify({ name: 'ECDSA', hash: 'SHA-256' }, key, raw, new TextEncoder().encode(`blink-seal 1 ${print} ${time}`));
      if (!good) return show('no', 'This file was changed after it was signed', 'Do not trust the date on it. Ask for the original file.');
      const when = new Date(time);
      const full = zone => when.toLocaleString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', hour: '2-digit', minute: '2-digit', second: '2-digit', timeZone: zone });
      show('yes', `This exact picture existed on ${full('Asia/Kolkata')} (India time)`, `That is ${full('UTC')} UTC, by the clock of blink.wedevit.in, not by the clock of the person’s PC. Nobody has changed the file since then.`, 'The picture also has a time written on it, from the person’s own PC. If the two are far apart, ask why.', 'This does not prove that what you see in the picture is true.');
      const url = URL.createObjectURL(file); if (last) URL.revokeObjectURL(last); last = url;
      if (!shot) say.append(Object.assign(new Image(), { src: url, alt: 'The picture you checked' }));
    } catch (e) {
      console.error(e);
      show('no', 'It could not be checked', 'Check your internet and try again, or use a newer browser.');
    }
  }
  // On a shared screenshot: check it by itself, and say nothing when it was never signed.
  const shot = $('shot');
  if (shot) {
    fetch(`/s/${shot.dataset.id}/file`).then(r => r.blob()).then(async blob => {
      const bytes = new Uint8Array(await blob.arrayBuffer());
      if (blob.type === 'image/png' && open(bytes).seals.length) check(blob);
    }).catch(() => {});
    return;
  }
  pick.addEventListener('change', () => { if (pick.files[0]) check(pick.files[0]); pick.value = ''; });
  addEventListener('dragover', e => { e.preventDefault(); box.classList.add('over'); });
  addEventListener('dragleave', () => box.classList.remove('over'));
  addEventListener('drop', e => { e.preventDefault(); box.classList.remove('over'); if (e.dataTransfer.files[0]) check(e.dataTransfer.files[0]); });
})();
