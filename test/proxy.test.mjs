/** The server that puts the fixes into every page on the way. */
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { mkdtemp, rm, utimes, writeFile } from 'node:fs/promises';
import { createServer, get, request } from 'node:http';
import { connect } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { brotliCompressSync, gzipSync } from 'node:zlib';
import { build } from '../src/patch.js';
import { allow, fresh, place, serve } from '../src/proxy.js';
import { browser, page, site } from './site.mjs';

const FIXES = [{ find: '.x', set: { 'aria-label': 'Schließen ✓' } }];
const script = build({ fixes: FIXES });
const HTML = page('<button class="x"><svg></svg></button>', { title: 'Grüße' });

/** A question to the server, answered with everything there is. */
const ask = (url, { method = 'GET', headers = {}, body } = {}) => new Promise((ok, no) => {
  const r = request(url, { method, headers }, async (res) => { const parts = []; for await (const c of res) parts.push(c); ok({ status: res.statusCode, headers: res.headers, body: Buffer.concat(parts) }); });
  r.on('error', no);
  r.end(body);
});
const VISIT = { accept: 'text/html,application/xhtml+xml', 'sec-fetch-dest': 'document' };

async function pair(pages, o = {}) {
  const s = await site(pages);
  const p = await serve(s.url, { script, ...o });
  return { ...p, to: s.url, close: async () => { await p.close(); await s.close(); } };
}

test('every page has the script as the first thing in its head, and the names are there', async () => {
  const s = await pair({ '/': HTML, '/gz': () => ({ text: gzipSync(HTML), headers: { 'content-encoding': 'gzip' } }), '/br': () => ({ text: brotliCompressSync(HTML), headers: { 'content-encoding': 'br' } }) });
  for (const path of ['/', '/gz', '/br', '/nothing']) {
    const r = await ask(s.url + path, { headers: VISIT });
    assert.equal(r.status, path === '/nothing' ? 404 : 200);
    assert.match(r.body.toString(), /<head><script>\/\*! Made with Unsnag/, path);
    assert.equal(r.headers['content-encoding'], undefined);
  }
  const p = await (await browser()).newPage();
  await p.goto(`${s.url}/gz`);
  assert.equal(await p.eval(() => document.querySelector('.x').getAttribute('aria-label')), 'Schließen ✓');
  assert.equal(await p.eval(() => document.title), 'Grüße');
  await p.close();
  await s.close();
});

test('what is not a page comes through byte by byte', async () => {
  const bytes = Buffer.from(Array.from({ length: 200000 }, (_, i) => (i * 7) % 256));
  const s = await pair({ '/p.png': () => ({ type: 'image/png', text: bytes }), '/api': () => ({ type: 'application/json', text: '{"html":"<head>"}' }), '/piece': '<tr><td>a piece</td></tr>', '/': HTML });
  assert.ok((await ask(`${s.url}/p.png`)).body.equals(bytes));
  assert.equal((await ask(`${s.url}/api`)).body.toString(), '{"html":"<head>"}');
  // A script that asks for a piece of HTML gets just that.
  assert.equal((await ask(`${s.url}/piece`, { headers: { accept: 'text/html', 'sec-fetch-dest': 'empty' } })).body.toString(), '<tr><td>a piece</td></tr>');
  assert.equal((await ask(`${s.url}/piece`, { headers: { accept: '*/*' } })).body.toString(), '<tr><td>a piece</td></tr>');
  assert.match((await ask(`${s.url}/`, { headers: { accept: 'text/html', 'sec-fetch-dest': 'empty' } })).body.toString(), /Made with Unsnag/);
  await s.close();
});

test('forms, redirects and logins work as before', async () => {
  let got;
  const s = await pair({
    'POST /buy': (req, body) => { got = { ...req.headers, body }; return { status: 303, headers: { location: `http://${req.headers.host}/thanks`, 'set-cookie': ['a=1; Domain=shop.example; Path=/; Secure; HttpOnly', '__Host-b=2; Path=/; Secure', 'c=3; SameSite=None; Secure'] } }; },
    '/thanks': (req) => page(`<p>${req.headers.cookie}</p>`),
  });
  const r = await ask(`${s.url}/buy`, { method: 'POST', body: 'n=2', headers: { origin: s.url, referer: `${s.url}/cart?x=1`, 'content-type': 'application/x-www-form-urlencoded', 'content-length': 3 } });
  assert.equal(got.body, 'n=2');
  assert.equal(got.origin, s.to);
  assert.equal(got.referer, `${s.to}/cart?x=1`);
  assert.equal(`http://${got.host}`, s.to);
  assert.equal(r.headers.location, `${s.url}/thanks`);
  assert.deepEqual(r.headers['set-cookie'], ['a=1; Path=/; HttpOnly', '__Host-b=2; Path=/; Secure', 'c=3; SameSite=Lax']);
  await s.close();
});

test('a page with a charset of its own keeps it', async () => {
  const old = Buffer.from('<!doctype html><html><head><meta charset="iso-8859-1"><title>x</title></head><body><button class="x"></button><p id="t">Gr\u00fc\u00dfe</p></body></html>', 'latin1');
  const s = await pair({ '/': () => ({ type: 'text/html', text: old }) });
  const r = await ask(`${s.url}/`, { headers: VISIT });
  assert.equal(r.headers['content-type'], 'text/html; charset=iso-8859-1');
  assert.ok(r.body.includes(Buffer.from('Gr\u00fc\u00dfe', 'latin1')));
  const p = await (await browser()).newPage();
  await p.goto(s.url);
  assert.equal(await p.eval(() => document.querySelector('.x').getAttribute('aria-label')), 'Schließen ✓');
  await p.close();
  await s.close();
});

test('a security policy lets our script in, and nothing else', async () => {
  const hash = createHash('sha256').update(script.trim()).digest('base64');
  const h = `'sha256-${hash}'`;
  assert.equal(allow("default-src 'self'", hash), `default-src 'self'; script-src 'self' ${h}`);
  assert.equal(allow("script-src 'none'; img-src *", hash), `script-src ${h}; img-src *`);
  assert.equal(allow("script-src 'nonce-a' 'unsafe-inline'", hash), `script-src 'nonce-a' 'unsafe-inline' ${h}`);
  assert.equal(allow("script-src 'self' 'unsafe-inline'", hash), "script-src 'self' 'unsafe-inline'");
  assert.equal(allow('img-src *', hash), 'img-src *');
  assert.equal(allow("script-src 'self'; script-src-elem https://a.example, default-src 'none'", hash), `script-src 'self'; script-src-elem https://a.example ${h}, default-src 'none'; script-src ${h}`);
  const s = await pair({ '/': () => ({ text: HTML, headers: { 'content-security-policy': "default-src 'self'; script-src 'self' 'nonce-abc'" } }) });
  const r = await ask(`${s.url}/`, { headers: VISIT });
  assert.equal(r.headers['content-security-policy'], `default-src 'self'; script-src 'self' 'nonce-abc' ${h}`);
  // The hash fits what really stands in the page.
  const [, inside] = /<script>([\s\S]*?)<\/script>/.exec(r.body.toString());
  assert.equal(createHash('sha256').update(inside).digest('base64'), hash);
  const p = await (await browser()).newPage();
  await p.goto(s.url);
  assert.equal(await p.eval(() => document.querySelector('.x').getAttribute('aria-label')), 'Schließen ✓');
  await p.close();
  await s.close();
});

test('the script finds its place in odd pages', () => {
  const at = (html) => `${html.slice(0, Math.max(0, place(html)))}|${html.slice(Math.max(0, place(html)))}`;
  assert.equal(at('<!-- <head> --><!DOCTYPE html><HTML lang=en><Head class="a"><title>'), '<!-- <head> --><!DOCTYPE html><HTML lang=en><Head class="a">|<title>');
  assert.equal(at('<!doctype html><title>x</title><p>'), '<!doctype html>|<title>x</title><p>');
  assert.equal(at('<html><body><header>'), '<html>|<body><header>');
  assert.equal(at('<header>hi</header>'), '|<header>hi</header>');
  assert.equal(at('<title>x</title>'), '|<title>x</title>');
});

test('live connections and slow pages go through', async () => {
  const server = createServer((req, res) => { res.writeHead(200, { 'content-type': 'text/html' }); res.write(`<!doctype html><html><head></head><body><p>first</p>${' '.repeat(2000)}`); setTimeout(() => res.end('<p>last</p></body></html>'), 400); });
  server.on('upgrade', (req, socket) => { socket.write(`HTTP/1.1 101 Switching\r\nupgrade: echo\r\nconnection: Upgrade\r\nx-origin: ${req.headers.origin}\r\n\r\n`); socket.pipe(socket); });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const to = `http://127.0.0.1:${server.address().port}`;
  const s = await serve(to, { script });
  // The first part is there long before the last one.
  const times = await new Promise((ok, no) => get(s.url, { headers: VISIT }, async (res) => { const t0 = Date.now(); let [first, text] = [-1, '']; for await (const c of res) { text += c; if (first < 0 && text.includes('first')) first = Date.now() - t0; } ok({ first, all: Date.now() - t0, text }); }).on('error', no));
  assert.ok(times.first < 200 && times.all >= 300, JSON.stringify({ ...times, text: '' }));
  assert.match(times.text, /Made with Unsnag[\s\S]*first[\s\S]*last/);
  const line = connect(Number(new URL(s.url).port), '127.0.0.1');
  line.write(`GET /live HTTP/1.1\r\nhost: ${new URL(s.url).host}\r\norigin: ${s.url}\r\nconnection: Upgrade\r\nupgrade: echo\r\n\r\n`);
  let heard = '';
  line.on('data', (d) => { heard += d; if (/\r\n\r\n$/.test(heard)) line.write('hello'); if (heard.endsWith('hello')) line.end(); });
  await new Promise((ok) => line.on('close', ok));
  assert.match(heard, /^HTTP\/1\.1 101 [\s\S]*hello$/);
  assert.match(heard, new RegExp(`x-origin: ${to}\r\n`));
  await s.close();
  server.closeAllConnections();
  server.close();
});

test('it is only for this computer, and it says so when the site is not there', async () => {
  const s = await pair({ '/': HTML });
  assert.equal((await ask(s.url, { headers: { host: 'evil.example' } })).status, 403);
  assert.equal((await ask(s.url, { headers: { host: 'localhost:1234' } })).status, 200);
  await s.close();
  const said = [];
  const gone = await serve(s.to, { script, on: (what, text) => said.push(text) });
  const r = await ask(gone.url);
  assert.equal(r.status, 502);
  assert.match(r.body.toString(), /does not answer/);
  assert.equal(said.length, 1);
  await gone.close();
});

test('a changed patch counts at once, a broken one does not', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'unsnag-test-'));
  const file = join(dir, 'p.json');
  const said = [];
  const next = fresh(file, (text) => said.push(text));
  let time = 1e9;
  const save = async (text) => { await writeFile(file, text); time += 10; await utimes(file, time, time); };
  assert.equal(await next(), '');
  assert.match(said.pop(), /There is no/);
  await next();
  assert.equal(said.length, 0);
  await save(JSON.stringify({ unsnag: 1, fixes: FIXES }));
  assert.match(await next(), /Schlie/);
  await save('{');
  assert.match(await next(), /Schlie/);
  assert.equal((await next(), said.length), 1);
  await save(JSON.stringify({ unsnag: 1, fixes: [{ find: '.y', set: { 'aria-label': 'Buy' } }] }));
  assert.match(await next(), /Buy/);
  await save(JSON.stringify({ unsnag: 1, fixes: [{ find: '.y', set: { onclick: 'steal()' } }] }));
  assert.match(await next(), /Buy/);
  assert.match(said.pop(), /may not be set/);
  await rm(dir, { recursive: true });
});
