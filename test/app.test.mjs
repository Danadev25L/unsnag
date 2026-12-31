/** Copies of the website: started, put back, and never left behind. */
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { App, enter, freePort, sideBySide } from '../src/app.js';
import { complete } from '../src/config.js';
import { judge, untouched } from '../src/judge.js';
import { tryOut } from '../src/source.js';
import { browser, page, scripted, site } from './site.mjs';

const SRC = new URL('../src/app.js', import.meta.url).href;
let dir;
before(async () => { dir = await mkdtemp(join(tmpdir(), 'unsnag-test-')); });
after(async () => { await rm(dir, { recursive: true }); });
const get = (url) => fetch(url).then((r) => r.text());
/** Counts how often it was asked. /zero puts it back. */
const COUNTER = `let n = 0; require('http').createServer((q, s) => { if (q.url === '/zero') n = 0; else n++; s.end(n + ' ' + process.pid); }).listen(process.env.PORT, '127.0.0.1');`;
const counter = async () => { const at = join(dir, 'counter.cjs'); await writeFile(at, COUNTER); return `node "${at}"`; };
const wait = async (test, ms = 3000) => { const end = Date.now() + ms; while (!(await test())) { if (Date.now() > end) return false; await new Promise((ok) => setTimeout(ok, 20)); } return true; };
const lives = (pid) => { try { process.kill(pid, 0); return true; } catch { return false; } };

test('one copy for all is put back before every visit', async () => {
  const serve = await counter();
  const app = new App(complete({ serve, keep: true, reset: '/zero', tasks: [] }));
  try {
    const [a, b] = [await app.use(get), await app.use(async (url) => { await get(url); return get(url); })];
    assert.deepEqual([a.split(' ')[0], b.split(' ')[0]], ['1', '2']);
    // It is one and the same.
    assert.equal(a.split(' ')[1], b.split(' ')[1]);
  } finally { await app.close(); }
  const use = async (reset) => { const x = new App(complete({ serve, keep: true, reset, tasks: [] })); try { return await x.use(get); } finally { await x.close(); } };
  await assert.rejects(use('echo "the database is asleep" && exit 4'), /"reset" did not work: the database is asleep/);
  const s = await site({ '/': 'x' });
  const lost = new App(complete({ site: s.url, reset: '/nowhere', tasks: [] }));
  await assert.rejects(lost.use(get), /"reset" did not work: \/nowhere answered 404/);
  await s.close();
});

test('it is known before the start whether visitors can have copies of their own', async () => {
  const good = await tryOut(complete({ serve: await counter(), tasks: [] }));
  assert.deepEqual([good.two, good.why], [true, '']);
  assert.ok(good.ms > 0 && good.ms < 20000);
  // This one insists on a file that only one can have, like a database that is locked.
  const lock = join(dir, 'lock.cjs');
  await writeFile(lock, `const fs = require('fs'); try { fs.mkdirSync('${join(dir, 'locked')}'); } catch { console.error('database is locked'); process.exit(1); } process.on('SIGTERM', () => { fs.rmdirSync('${join(dir, 'locked')}'); process.exit(); }); ${COUNTER}`);
  const one = await tryOut(complete({ serve: `node "${lock}"`, tasks: [] }));
  assert.equal(one.two, false);
  assert.match(one.why, /database is locked/);
  await assert.rejects(tryOut(complete({ serve: 'exit 1', tasks: [] })), /stopped right after its start/);
});

test('a copy never gets a port on which somebody else answers', async () => {
  const one = await freePort();
  const others = await Promise.all([1, 2].map((k) => new Promise((ok) => { const s = createServer((q, r) => r.end('somebody else')); s.once('error', () => ok(null)); s.listen(20000 + ((one - 20000 + k) % 12000), '127.0.0.1', () => ok(s)); })));
  try {
    const next = await freePort();
    assert.ok(others.every((s) => s?.address()?.port !== next), 'the port is taken');
    assert.ok(next > one || next < one - 6000, 'the ports go up');
  } finally { for (const s of others) s?.close(); }
});

test('nothing stays behind, not even when Unsnag is killed the hard way', async () => {
  // The site starts another program, as many do. All of it has to go.
  const deep = join(dir, 'deep.cjs');
  await writeFile(deep, `const c = require('child_process').spawn(process.execPath, ['-e', 'setInterval(() => {}, 1000)'], { stdio: 'ignore' }); require('http').createServer((q, s) => s.end(process.pid + ' ' + c.pid)).listen(process.env.PORT, '127.0.0.1');`);
  const serve = `node "${deep}"`;
  const app = new App(complete({ serve, tasks: [] }));
  const pids = (await app.use(get)).split(' ').map(Number);
  await app.close();
  assert.ok(await wait(() => !pids.some(lives)), 'after a normal end');

  const code = `import { App } from ${JSON.stringify(SRC)}; const app = new App({ serve: ${JSON.stringify(serve)}, cwd: process.cwd(), keep: true }); app.use(async (url) => { console.log(await (await fetch(url)).text()); await new Promise((ok) => setTimeout(ok, 60000)); });`;
  const c = spawn(process.execPath, ['--input-type=module', '-e', code], { cwd: fileURLToPath(new URL('..', import.meta.url)), stdio: ['ignore', 'pipe', 'inherit'] });
  const left = String(await new Promise((ok) => c.stdout.once('data', ok))).trim().split(' ').map(Number);
  assert.ok(left.every(lives));
  c.kill('SIGKILL');
  assert.ok(await wait(() => !left.some(lives)), 'after kill -9');
});

test('jobs run side by side, but not too many, and in order', async () => {
  let [now, most] = [0, 0];
  const jobs = [30, 5, 20, 1, 10].map((ms, i) => async () => { most = Math.max(most, ++now); await new Promise((ok) => setTimeout(ok, ms)); now--; return i; });
  assert.deepEqual(await sideBySide(jobs, 2), [0, 1, 2, 3, 4]);
  assert.equal(most, 2);
  assert.deepEqual(await sideBySide([], 4), []);
});

test('the door is opened before a visit, and a check knows an untouched site', async () => {
  const s = await site({
    '/': (req) => page(req.headers.cookie ? '<h1>Hello Ada</h1><p>3 open orders</p>' : '<h1>Sign in</h1>'),
    'POST /login': () => ({ headers: { 'set-cookie': 'who=ada; Path=/' }, text: 'ok' }),
  });
  const b = await browser();
  const config = complete({ site: s.url, enter: "await fetch('/login', { method: 'POST' })", tasks: [] });
  const app = new App(config);
  const ask = (done, more = {}) => untouched({ browser: b, app, task: { name: 't', goal: 'g', done, ...more } });
  try {
    assert.deepEqual(await ask({ text: 'Hello Ada' }), { passed: true, broken: '' });
    assert.deepEqual(await ask({ text: 'No open orders' }), { passed: false, broken: '' });
    assert.deepEqual(await ask({ text: 'x' }, { start: '/gone' }), { passed: false, broken: '/gone cannot be opened (404)' });
    const p = await b.newPage();
    await assert.rejects(enter(p, s.url, 'nothing.there()'), /"enter" did not work/);
    // A sentence is for the AI. What it says stays, and what it costs is counted.
    await enter(p, s.url, config.enter);
    await p.goto(s.url);
    const ai = scripted(({ text }) => ({ ok: /HAS TO BE TRUE: Ada has orders/.test(text) && /3 open orders/.test(text) && /1\. clicked it/.test(text), why: 'three are open' }));
    const r = await judge(p, { name: 't', goal: 'g', done: { text: 'Hello', see: 'Ada has orders' } }, { answer: '', told: ['clicked it'], site: s.url, ai });
    assert.deepEqual([r.ok, r.why, r.spent.calls, ai.seen.length], [true, 'three are open', 1, 1]);
    // If the exact part is wrong already, nobody has to be asked.
    assert.equal((await judge(p, { name: 't', goal: 'g', done: { text: 'Goodbye', see: 'x' } }, { answer: '', told: [], site: s.url, ai })).ok, false);
    assert.equal(ai.seen.length, 1);
    await p.close();
  } finally { await app.close(); await s.close(); }
});
