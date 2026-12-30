// Saves feature requests, and signs dates for Blink. Everything else on the site is a plain file.
import { share, sweep } from './share.js';

const answer = status => new Response(null, { status, headers: { 'cache-control': 'no-store' } });

// Signs "this fingerprint was here at this time". Only the fingerprint arrives, and nothing is kept.
async function seal(req, env) {
  if (req.method !== 'POST') return answer(405);
  const { success } = await env.SEALS.limit({ key: req.headers.get('cf-connecting-ip') || 'none' });
  if (!success) return answer(429);
  if (Number(req.headers.get('content-length')) !== 64) return answer(400);
  const print = await req.text();
  if (!/^[0-9a-f]{64}$/.test(print)) return answer(400);
  const time = new Date().toISOString().slice(0, 19) + 'Z';
  const raw = Uint8Array.from(atob(env.SEAL_KEY), c => c.charCodeAt(0));
  const key = await crypto.subtle.importKey('pkcs8', raw, { name: 'ECDSA', namedCurve: 'P-256' }, false, ['sign']);
  const sign = await crypto.subtle.sign({ name: 'ECDSA', hash: 'SHA-256' }, key, new TextEncoder().encode(`blink-seal 1 ${print} ${time}`));
  const hex = [...new Uint8Array(sign)].map(b => b.toString(16).padStart(2, '0')).join('');
  return new Response(`1 ${time} ${hex}`, { headers: { 'content-type': 'text/plain', 'cache-control': 'no-store' } });
}

export default {
  async fetch(req, env) {
    const url = new URL(req.url);
    if (url.pathname === '/api/seal') return seal(req, env).catch(e => { console.error(e); return answer(500); });
    const shared = await share(req, env, url).catch(e => { console.error(e); return answer(500); });
    if (shared) return shared;
    if (url.pathname !== '/api/wish') return env.ASSETS.fetch(req);
    if (req.method !== 'POST') return answer(405);
    if (req.headers.get('origin') !== url.origin) return answer(403);
    if (!(req.headers.get('content-type') || '').startsWith('application/json')) return answer(415);
    // Counted in memory for a minute, never saved.
    const { success } = await env.LIMIT.limit({ key: req.headers.get('cf-connecting-ip') || 'none' });
    if (!success) return answer(429);
    const body = await req.text();
    if (body.length > 8000) return answer(413);
    let wish;
    try { wish = JSON.parse(body); } catch { return answer(400); }
    const text = String(wish?.text ?? '').trim(), contact = String(wish?.contact ?? '').trim();
    if (wish?.site) return answer(201);            // a robot filled the hidden box
    if (text.length < 5 || text.length > 1000 || contact.length > 120 || !/^[^\s@]+@[^\s@]+\.[^\s@]+$/.test(contact)) return answer(400);
    try {
      // At most 300 a day, so nobody can fill the database. The same words twice in a day are kept once.
      const { today, same } = await env.DB.prepare(
        "SELECT count(*) AS today, coalesce(sum(text = ?1 AND contact = ?2), 0) AS same FROM wishes WHERE made > datetime('now', '-1 day')",
      ).bind(text, contact).first();
      if (same) return answer(201);
      if (today >= 300) return answer(429);
      await env.DB.prepare('INSERT INTO wishes (text, contact) VALUES (?1, ?2)').bind(text, contact).run();
    } catch (e) {
      console.error(e);
      return answer(500);
    }
    return answer(201);
  },
  scheduled: (_, env, ctx) => ctx.waitUntil(sweep(env)),
};
