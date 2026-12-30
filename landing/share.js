// A screenshot on a link. Off until the bucket SHOTS is connected: then /api/shot and /s/ answer.
// Each picture has two secrets: the link, and a key that deletes it. Only the key's hash is kept.
const MOST = 5_000_000;                    // one picture
const ROOM = 8_000_000_000;                // all pictures; Cloudflare gives 10 GB free
const A_DAY = 500;
const DAYS = [1, 7, 30];
const KINDS = { 'image/png': [137, 80, 78, 71, 13, 10, 26, 10], 'image/jpeg': [255, 216, 255] };
const HEAD = { 'cache-control': 'no-store', 'x-content-type-options': 'nosniff', 'referrer-policy': 'no-referrer', 'x-robots-tag': 'noindex, nofollow' };

const say = (status, words = '') => new Response(words, { status, headers: { ...HEAD, 'content-type': 'text/plain; charset=utf-8' } });
const code = n => btoa(String.fromCharCode(...crypto.getRandomValues(new Uint8Array(n)))).replace(/\+/g, '-').replace(/\//g, '_').replace(/=/g, '');
const hash = async text => [...new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)))].map(b => b.toString(16).padStart(2, '0')).join('');
const find = (env, id) => env.DB.prepare("SELECT * FROM shots WHERE id = ?1 AND until > datetime('now') AND hidden = 0").bind(id).first();

async function add(req, env, url) {
  const days = Number(url.searchParams.get('days') ?? 7), size = Number(req.headers.get('content-length'));
  if (!DAYS.includes(days) || !size) return say(400);
  if (size > MOST) return say(413);
  const bytes = new Uint8Array(await req.arrayBuffer());
  const kind = Object.keys(KINDS).find(kind => KINDS[kind].every((v, i) => bytes[i] === v));
  if (!kind) return say(415);
  if (bytes.length > MOST) return say(413);
  const id = code(16), key = code(16);
  // The line comes first and only if there is room, so many at once cannot go over.
  const { meta } = await env.DB.prepare(
    `INSERT INTO shots (id, until, size, kind, key) SELECT ?1, datetime('now', ?2), ?3, ?4, ?5
     WHERE (SELECT coalesce(sum(size), 0) FROM shots) + ?3 <= ${ROOM} AND (SELECT count(*) FROM shots WHERE made > datetime('now', '-1 day')) < ${A_DAY}`,
  ).bind(id, `+${days} days`, bytes.length, kind, await hash(key)).run();
  if (!meta.changes) return say(507);
  try { await env.SHOTS.put(id, bytes, { httpMetadata: { contentType: kind } }); } catch (e) {
    await env.DB.prepare('DELETE FROM shots WHERE id = ?1').bind(id).run();
    throw e;
  }
  return say(201, `${url.origin}/s/${id} ${key}`);
}

async function remove(req, env, id) {
  const key = await req.text();
  if (key.length > 60) return say(400);
  const mine = await env.DB.prepare('SELECT id FROM shots WHERE id = ?1 AND key = ?2').bind(id, await hash(key)).first();
  if (!mine) return say(403);
  await env.SHOTS.delete(id);
  await env.DB.prepare('DELETE FROM shots WHERE id = ?1').bind(id).run();
  return say(200, 'deleted');
}

const page = shot => `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>A screenshot | Blink</title>
<meta name="robots" content="noindex,nofollow">
<meta name="theme-color" content="#fbb518">
<link rel="icon" href="/icon.svg" type="image/svg+xml">
<link rel="stylesheet" href="/style.css">
<link rel="stylesheet" href="/uses.css">
</head>
<body>
<header class="uses-top">
  <p><a href="/">Blink</a></p>
  <h1>Someone shared a screenshot with you</h1>
  <p>This page and the picture are deleted on ${new Date(shot.until.replace(' ', 'T') + 'Z').toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'Asia/Kolkata' })}. Anyone who has the link can see it.</p>
</header>
<main class="uses" id="shot" data-id="${shot.id}">
  <p class="shot"><a href="/s/${shot.id}/file"><img src="/s/${shot.id}/file" alt="The shared screenshot"></a></p>
  <div id="say" role="status" tabindex="-1"></div>
  <p class="shot"><a class="btn main" href="/s/${shot.id}/file" download="Blink screenshot.${shot.kind === 'image/png' ? 'png' : 'jpg'}">Download it</a></p>
  <section>
    <h2>Is something wrong with this picture?</h2>
    <p>If it shows your private details, or something illegal or cruel, report it. It is taken off this page at once, and a person at Blink looks at it.</p>
    <p><button class="btn" id="report" type="button">Report this picture</button> <button class="btn" id="remove" type="button" hidden>Delete my picture</button></p>
    <p id="done" role="status"></p>
  </section>
</main>
<footer><p class="small">Made with <a href="/">Blink</a>, a free screenshot app for Windows. <a href="/privacy">Privacy</a></p></footer>
<script src="/check.js" defer></script>
<script src="/shot.js" defer></script>
</body>
</html>`;

const gone = () => new Response(`<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Not here any more | Blink</title><link rel="stylesheet" href="/style.css"><link rel="stylesheet" href="/uses.css"><header class="uses-top"><p><a href="/">Blink</a></p><h1>This screenshot is not here any more</h1><p>Its time was over, it was deleted, or someone reported it. Ask the person who sent it for a new one.</p></header></html>`,
  { status: 404, headers: { ...HEAD, 'content-type': 'text/html; charset=utf-8', 'content-security-policy': CSP } });
const CSP = "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; img-src 'self' blob:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/** The answer, or null when the address is not about shared pictures. */
export async function share(req, env, url) {
  const at = url.pathname.match(/^\/(api\/shot|s)(?:\/([\w-]{22}))?(?:\/(file|report|delete))?$/);
  if (!env.SHOTS || !at) return null;
  const [, where, id, what] = at;
  if (where === 'api/shot') {
    if (req.method !== 'POST') return say(405);
    const { success } = await env.LIMIT.limit({ key: 'shot ' + (req.headers.get('cf-connecting-ip') || 'none') });
    if (!success) return say(429);
    if (!id) return what ? say(404) : add(req, env, url);
    if (what === 'delete') return remove(req, env, id);
    if (what !== 'report' || req.headers.get('origin') !== url.origin) return say(403);
    // One report is enough to hide it. The file stays until its time is over, for whoever looks into it.
    await env.DB.prepare('UPDATE shots SET hidden = 1 WHERE id = ?1').bind(id).run();
    return say(200, 'hidden');
  }
  if (req.method !== 'GET' && req.method !== 'HEAD') return say(405);
  const shot = id && (!what || what === 'file') && await find(env, id);
  if (!shot) return gone();
  if (!what) return new Response(page(shot), { headers: { ...HEAD, 'content-type': 'text/html; charset=utf-8', 'content-security-policy': CSP } });
  const file = await env.SHOTS.get(id);
  return file ? new Response(file.body, { headers: { ...HEAD, 'content-type': shot.kind, 'content-length': String(shot.size), 'content-security-policy': "default-src 'none'; sandbox" } }) : gone();
}

/** Once a day: what is over is deleted for good. */
export async function sweep(env) {
  if (!env.SHOTS) return;
  for (;;) {
    const { results } = await env.DB.prepare("SELECT id FROM shots WHERE until <= datetime('now') LIMIT 100").all();
    if (!results.length) return;
    const ids = results.map(row => row.id);
    await env.SHOTS.delete(ids);
    await env.DB.batch(ids.map(id => env.DB.prepare('DELETE FROM shots WHERE id = ?1').bind(id)));
  }
}
