// Makes the key that signs dates, once. The private half goes straight into Cloudflare and is never
// written to a file; the public half goes into public/seal-key.json, where anyone can check with it.
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
const out = `${import.meta.dirname}/public/seal-key.json`;
if (fs.existsSync(out)) throw new Error('There is a key already. A new one would break every date signed before.');
const { publicKey, privateKey } = await crypto.subtle.generateKey({ name: 'ECDSA', namedCurve: 'P-256' }, true, ['sign', 'verify']);
const secret = Buffer.from(await crypto.subtle.exportKey('pkcs8', privateKey)).toString('base64');
const put = spawnSync('npx --no-install wrangler secret put SEAL_KEY', { cwd: import.meta.dirname, input: secret, shell: true, stdio: ['pipe', 'inherit', 'inherit'] });
if (put.status !== 0) throw new Error('The key was not saved.');
const { kty, crv, x, y } = await crypto.subtle.exportKey('jwk', publicKey);
fs.writeFileSync(out, JSON.stringify({ kty, crv, x, y }) + '\n');
console.log('saved');
