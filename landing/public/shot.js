// The buttons on a shared screenshot. The key that deletes it is after # and never reaches the server's address.
(() => {
  const id = document.getElementById('shot').dataset.id, $ = id => document.getElementById(id), key = location.hash.slice(1);
  const ask = async (what, body, good) => {
    $('done').textContent = 'One moment…';
    const ok = await fetch(`/api/shot/${id}/${what}`, { method: 'POST', body }).then(r => r.ok, () => false);
    $('done').textContent = ok ? good : 'That did not work. Check your internet and try again in a minute.';
    if (ok) { $('report').hidden = $('remove').hidden = true; document.querySelectorAll('.shot').forEach(e => e.remove()); $('say').remove(); }
  };
  $('report').addEventListener('click', () => confirm('Report this picture? It disappears for everyone.') && ask('report', '', 'Thank you. The picture is off this page.'));
  if (key) { $('remove').hidden = false; $('remove').addEventListener('click', () => confirm('Delete this picture for everyone?') && ask('delete', key, 'Your picture is deleted.')); }
})();
