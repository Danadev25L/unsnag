/** The first look, without an AI. */
import assert from 'node:assert/strict';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { crawl, look, scan, UNCLEAR } from '../src/scan.js';
import { browser, page, site } from './site.mjs';

const SHAPE = '<svg viewBox="0 0 9 9"><path d="M1 1h7"/></svg>';

test('everything that does not say what it is gets found, and why', async () => {
  const s = await site({
    '/': page(`<a href="/about">About us</a>
      <div class="card" onclick="go()">${SHAPE}</div><div class="card" onclick="go()">${SHAPE}</div>
      <button class="ib big">${SHAPE}</button><button title="Help me">${SHAPE}</button>
      <input class="mail" type="text"><label>Name <input type="text"></label>
      <button class="plus">+</button><button>OK</button>
      <button class="tab active">Red</button><button class="tab">Blue</button><button class="tab active" aria-pressed="true">Green</button>
      <div class="row"><span>Tea</span><button class="gone">Take out</button></div>
      <a href="/about" class="star" data-kind="rate">${SHAPE}</a>`, { style: 'div,button{cursor:pointer}.row{cursor:default}.gone{display:none}.row:hover .gone{display:inline}', script: 'function go(){}' }),
    '/about': page('<h1>About</h1><a href="/">Home</a>', { title: 'About' }),
  });
  try {
    const r = await look(await browser(), s.url);
    const has = (what, find) => r.findings.find((f) => f.what === what && f.find === find);
    assert.equal(has('role', 'div.card')?.count, 2, JSON.stringify(r.findings, null, 1));
    assert.equal(has('name', 'button.ib.big')?.count, 1);
    assert.equal(has('name', 'a.star')?.count, 1);
    assert.equal(has('field', 'input.mail')?.count, 1);
    assert.equal(has('sign', 'button.plus')?.name, '+');
    assert.equal(has('mouse', 'button.gone')?.name, 'Take out');
    // One is on and says so, one is on and only looks like it.
    assert.deepEqual([has('state', 'button.tab')?.count, has('state', 'button.tab')?.mark], [1, 'active']);
    // What is clear is not in the list: the link, OK, the field with a label, the picture with a title.
    assert.ok(!r.findings.some((f) => /About us|OK|Name|Help me/.test(f.name)));
    assert.deepEqual(r.pages.map((p) => [p.path, p.title]), [['/', 'Test'], ['/about', 'About']]);
    assert.equal(r.controls - r.clear, 8);
    // The worst comes first.
    const rank = Object.keys(UNCLEAR);
    assert.deepEqual(r.findings.map((f) => rank.indexOf(f.what)), r.findings.map((f) => rank.indexOf(f.what)).sort());

    // With fixes in it there is less to find.
    const fixed = await look(await browser(), s.url, { fixes: [{ find: '.card', set: { role: 'button', 'aria-label': 'Card {index}' } }, { find: '.tab', set: { 'aria-pressed': '{is:.active}' } }] });
    assert.equal(fixed.controls - fixed.clear, 5, JSON.stringify(fixed.findings.map((f) => [f.what, f.find])));
  } finally { await s.close(); }
});

test('it sees every kind of page, but not the same kind again and again, and touches nothing', async () => {
  const asked = [];
  const many = Array.from({ length: 30 }, (_, i) => `<a href="/item/${i + 1}">Item ${i + 1}</a><a href="/words/word-${'abcdefghij'[i % 10]}">w</a>`).join('');
  const all = (req) => { asked.push(`${req.method} ${req.url}`); return page(`<h1>${req.url}</h1><a href="/">Home</a><a href="/list?page=2">More</a>${req.url === '/' ? many : ''}<a href="/logout">Leave</a><a href="/cart/add/3">Buy</a><a href="/file.pdf">PDF</a><a href="?action=delete">x</a><a href="https://other.example/">Other</a><a href="mailto:a@b.example">Mail</a><form method="post" action="/send"><button>Send</button></form>`); };
  const s = await site({ '*': all });
  try {
    const seen = await crawl(await browser(), s.url, async (p) => (await p.where()).title);
    const kinds = Map.groupBy(seen, (x) => x.kind);
    assert.deepEqual([kinds.get('/item/*').length, seen.filter((x) => x.kind.startsWith('/words/')).length], [2, 3]);
    assert.ok(seen.some((x) => x.path === '/list?page=2'));
    assert.ok(!asked.some((a) => /logout|cart|pdf|delete|POST/.test(a)), asked.join(' '));
    asked.length = 0;
    assert.equal((await crawl(await browser(), s.url, async () => 1, { max: 3 })).length, 3);
    assert.ok(asked.filter((a) => !/favicon/.test(a)).length <= 3);
    // Where to begin can be said as well.
    assert.equal((await crawl(await browser(), s.url, async () => 1, { start: ['/deep/inside'], max: 1 }))[0].path, '/deep/inside');
  } finally { await s.close(); }
  await assert.rejects(crawl(await browser(), s.url, async () => 1), /./);
});

test('a page that breaks does not stop the others, and a login comes first', async () => {
  const s = await site({
    '/': (req) => page(/in=1/.test(req.headers.cookie || '') ? '<a href="/a">A</a><a href="/broken">B</a><a href="/away">C</a>' : '<h1>Sign in</h1>'),
    '/a': page('<h1>A</h1>'), '/broken': () => ({ status: 500, text: 'oh no' }), '/away': () => ({ status: 302, headers: { location: 'https://127.0.0.1:1/' } }),
  });
  try {
    const seen = await crawl(await browser(), s.url, async (p) => p.eval(() => document.body.innerText), { code: "document.cookie = 'in=1'" });
    assert.deepEqual(seen.map((x) => x.path), ['/', '/a']);
    const out = await crawl(await browser(), s.url, async () => 1);
    assert.deepEqual(out.map((x) => x.path), ['/']);
  } finally { await s.close(); }
});

test('a password that the website writes into its own HTML is not passed on', async () => {
  const s = await site({ '/': page('<input class="pw" type="password" value="hunter2222"><span onclick="go()" class="show"><input type="password" value="hunter2222"></span>') });
  try {
    const r = await look(await browser(), s.url);
    assert.ok(r.findings.some((f) => f.find === 'input.pw'), JSON.stringify(r.findings));
    assert.ok(!JSON.stringify(r).includes('hunter2222'));
  } finally { await s.close(); }
});

test('a folder is enough', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'unsnag-test-'));
  try {
    await writeFile(join(dir, 'index.html'), page('<button></button><a href="two">Two</a>'));
    await writeFile(join(dir, 'two.html'), page('<a href="./">One</a>', { title: 'Two' }));
    const r = await scan({ folder: dir }, { browser: await browser() });
    assert.deepEqual([r.pages.map((p) => p.path), r.controls, r.clear, r.findings[0].what], [['/', '/two'], 3, 2, 'name']);
  } finally { await rm(dir, { recursive: true }); }
});
