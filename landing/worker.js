// Saves feature requests. Everything else on the site is a plain file.
const answer = status => new Response(null, { status, headers: { 'cache-control': 'no-store' } });

export default {
  async fetch(req, env) {
    const url = new URL(req.url);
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
    if (text.length < 5 || text.length > 1000 || contact.length > 120) return answer(400);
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
};
