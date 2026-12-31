import assert from 'node:assert/strict';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { App, sideBySide } from '../src/app.js';
import { complete, loadConfig } from '../src/config.js';
import { judge } from '../src/judge.js';
import { States } from '../src/states.js';
import { visit } from '../src/visit.js';
import { browser, page, scripted, site } from './site.mjs';

const TASK = { goal: 'Buy it', done: { text: 'Thank you' } };

test('unsnag.json: what is missing is filled in, what is wrong is said', async () => {
  const c = complete({ serve: 'npm start', tasks: [TASK, { goal: 'x'.repeat(80), done: 'It worked' }] }, { dir: '/shop' });
  assert.equal(c.tries, 3);
  assert.equal(c.patch, '/shop/unsnag.patch.json');
  assert.deepEqual(c.tasks.map((t) => [t.start, t.name.length]), [['/', 6], ['/', 60]]);
  assert.equal(complete({ site: 'http://localhost:3000/', reset: '/reset', tasks: [TASK] }).parallel, 1);

  const bad = (o, re) => assert.throws(() => complete({ serve: 'npm start', tasks: [TASK], ...o }), re);
  bad({ serve: '' }, /needs "site"/);
  bad({ colour: 1 }, /"colour" is not known/);
  bad({ tasks: [{ done: 'x' }] }, /task 1 has no "goal"/);
  bad({ tasks: [{ goal: 'x' }] }, /how to tell that it worked/);
  bad({ tasks: [{ goal: 'x', done: { texts: 'y' } }] }, /"texts" is not known in "done"/);
  bad({ tasks: [TASK, TASK] }, /two tasks are called "Buy it"/);
  bad({ site: 'https://example.com' }, /public website.*--live/);
  bad({ hosts: 'pay.example.com' }, /"hosts" has to be a list of websites/);
  bad({ hosts: ['not a host'] }, /"hosts" has to be a list of websites/);
  assert.equal(complete({ site: 'https://example.com', tasks: [] }, { live: true }).live, true);

  const dir = await mkdtemp(join(tmpdir(), 'unsnag-'));
  try {
    await assert.rejects(loadConfig(join(dir, 'unsnag.json')), /unsnag init/);
    await writeFile(join(dir, 'unsnag.json'), '{ "serve": ');
    await assert.rejects(loadConfig(join(dir, 'unsnag.json')), /not valid JSON/);
    await writeFile(join(dir, 'other.json'), '{ "colour": 1 }');
    await assert.rejects(loadConfig(join(dir, 'other.json')), /other\.json: "colour" is not known/);
    await writeFile(join(dir, 'unsnag.json'), JSON.stringify({ serve: 'x', tasks: [TASK] }));
    assert.deepEqual([(await loadConfig(join(dir, 'unsnag.json'), { over: { tries: 5 } })).tries, (await loadConfig(join(dir, 'unsnag.json'))).cwd], [5, dir]);
  } finally { await rm(dir, { recursive: true }); }
});

test('every visitor gets a fresh copy of the site', async () => {
  const code = 'let n=0;require("http").createServer((q,s)=>s.end(String(++n))).listen(process.env.PORT,"127.0.0.1")';
  const app = new App(complete({ serve: `node -e '${code}'`, tasks: [] }));
  const ask = (url) => fetch(url).then((r) => r.text());
  try {
    const seen = await sideBySide(Array.from({ length: 4 }, () => () => app.use(async (url) => [await ask(url), await ask(url), url])), 3);
    // The first answer was used up by the question whether the copy is ready.
    assert.deepEqual(seen.map(([a, b]) => [a, b]), Array(4).fill(['2', '3']));
    assert.equal(new Set(seen.map((x) => x[2])).size, 4);
  } finally { await app.close(); }

  const one = new App(complete({ serve: `node -e '${code}'`, keep: true, reset: 'node -e "fetch(process.env.SITE)"', tasks: [] }));
  try { assert.deepEqual([await one.use(ask), await one.use(ask)], ['3', '5']); } finally { await one.close(); }

  const broken = new App(complete({ serve: 'echo "no database" && exit 3', tasks: [] }));
  try { await assert.rejects(broken.use(ask), /stopped right after its start[\s\S]*no database/); } finally { await broken.close(); }
});

test('the judge believes the page, not the visitor', async () => {
  const s = await site({ '/': page('<h1>Your cart</h1><p>2 × Blue mug</p><button aria-label="Order now">→</button><p hidden>Sold out</p>'), '/orders': page('<p>No orders yet</p>') });
  const p = await (await browser()).newPage({ plain: true });
  const ai = scripted(({ text }) => ({ ok: /2 × Blue mug/.test(text) && !/Order now/.test(text), why: 'as it stands there' }));
  const ask = async (done, answer = '') => { await p.goto(`${s.url}/?step=2`); return judge(p, { name: 't', goal: 'g', done }, { answer, told: [], site: s.url, ai }); };
  try {
    assert.equal((await ask({ text: ['blue  mug', 'your cart'], not: 'sold out' })).ok, true);
    assert.match((await ask({ text: 'Red mug' })).why, /"Red mug" cannot be read at the end/);
    assert.match((await ask({ not: 'Blue mug' })).why, /can still be read/);
    // Hidden names are not on the page as far as people are concerned.
    assert.equal((await ask({ text: 'Order now' })).ok, false);
    assert.match((await ask({ at: '/orders', text: 'Blue mug' })).why, /on \/orders/);
    assert.equal((await ask({ url: '/?step=*' })).ok, true);
    assert.match((await ask({ url: '/thanks' })).why, /it ended on \/\?step=2, not on \/thanks/);
    assert.equal((await ask({ answer: '12.50' }, 'It costs $12.50 now')).ok, true);
    assert.equal((await ask({ answer: '/^\\$?12[.,]50$/' }, 'It costs $12.50 now')).ok, false);
    assert.equal((await ask({ js: 'fetch("/orders").then((r) => r.ok)' })).ok, true);
    assert.equal((await ask({ js: 'document.title === "x"' })).ok, false);
    await assert.rejects(ask({ js: 'nothing.there' }), /The check of "t" does not run/);
    assert.equal(ai.seen.length, 0);
    const r = await ask('Two blue mugs are in the cart');
    assert.deepEqual([r.ok, r.why, r.spent.calls], [true, 'as it stands there', 1]);
  } finally { await p.close(); await s.close(); }
});

test('a visitor sees the page like other AI agents do, acts, and is judged', async () => {
  const shop = page('<h1>Tea</h1><div class="card"><h3>Green tea</h3><span class="buy" onclick="document.querySelector(\'p\').textContent=\'1 in the cart\'"><svg viewBox="0 0 9 9"><path d="M1 1h7"/></svg></span></div><p>Nothing in the cart</p>', { style: '.buy{cursor:pointer;display:block;width:20px;height:20px}' });
  const s = await site({ '/': shop });
  const app = { config: {}, use: (job) => job(s.url) };
  const states = new States();
  const task = complete({ site: s.url, tasks: [{ goal: 'Put the tea into the cart', done: { text: '1 in the cart' } }] }).tasks[0];
  const go = async (script, more = {}) => visit({ browser: await browser(), app, states, task, ai: scripted(script), ...more });
  try {
    let views = [];
    const click = ({ text }) => { views.push(text); return text.includes('1 in the cart') ? 'done it is in the cart' : `click ${/\[ref=(\d+)\] \[cursor=pointer\]/.exec(text)?.[1] || /button "Put [^\n]*\[ref=(\d+)\]/.exec(text)[1]}`; };
    const r = await go(click);
    assert.deepEqual([r.ok, r.said, r.answer, r.steps, r.acts.length], [true, 'done', 'it is in the cart', 2, 1]);
    assert.match(views[0], /- heading "Tea" \[level=1\] \[ref=\d+\]\n[\s\S]*- generic \[ref=\d+\] \[cursor=pointer\]\n[\s\S]*- paragraph \[ref=\d+\]: Nothing in the cart/);
    // Both pages it saw are kept, and what it did on them.
    assert.deepEqual(r.turns.map((t) => [states.get(t.state).kind, t.did.length]), [['/', 1], ['/', 0]]);
    assert.notEqual(r.turns[0].state, r.turns[1].state);
    assert.match(states.get(r.turns[0].state).html, /data-un-click/);

    // With a patch the same visitor sees a name, and the kept page is still the website's own.
    views = [];
    const f = await go(click, { fixes: [{ find: '.buy', set: { role: 'button', 'aria-label': 'Put {text:h3} into the cart' } }] });
    assert.equal(f.ok, true);
    assert.match(views[0], /- button "Put Green tea into the cart" \[ref=\d+\]/);
    assert.equal(f.turns[0].state, r.turns[0].state);

    // Saying it does not make it true.
    const lie = await go(() => 'done all in the cart');
    assert.deepEqual([lie.ok, lie.said], [false, 'done']);
    assert.match(lie.why, /cannot be read at the end/);
    const up = await go(() => 'fail there is no button');
    assert.deepEqual([up.ok, up.said, up.why], [false, 'fail', 'there is no button']);
  } finally { await s.close(); }
});

test('visitors stay on the website, and passwords are not kept', async () => {
  const calls = [];
  const other = await site({ '*': (req) => { calls.push(req.url); return page('<h1>Another website</h1>'); } });
  // All names with this end are on the own computer, so two of them can be two websites.
  const away = other.url.replace('127.0.0.1', 'pay.localhost');
  const s = await site({ '/': page(`<h1>Shop</h1><a href="${away}/pay">Pay there</a><button onclick="location.href='${away}/sent'">Send me there</button><input type="password" value="hunter2222" aria-label="Password"><p>Thank you</p>`) });
  const here = s.url.replace('127.0.0.1', 'shop.localhost');
  const states = new States();
  const { tasks: [task] } = complete({ site: here, tasks: [TASK] });
  const go = async (hosts, script) => visit({ browser: await browser(), app: { config: { hosts }, use: (job) => job(here) }, states, task, ai: scripted(script) });
  const press = (text, name) => `click ${new RegExp(`"${name}" \\[ref=(\\d+)\\]`).exec(text)[1]}`;
  try {
    const seen = [];
    const r = await go(undefined, ({ text }) => { seen.push(text); return [() => press(text, 'Pay there'), () => press(text, 'Send me there'), () => 'done'][seen.length - 1](); });
    assert.deepEqual([r.ok, r.steps], [true, 3]);
    assert.match(seen[1], /pay\.localhost is not on the list of allowed websites/);
    assert.match(seen[2], /so I went back/);
    assert.ok(!seen.join('').includes('Another website'));
    assert.ok(!calls.includes('/pay'), 'a link that leads away is not even opened');
    assert.ok(r.turns.every((t) => states.get(t.state).kind === '/'));
    assert.ok([...states.all.values()].every((x) => x.html.includes('Pay there') && !x.html.includes('hunter2222')));

    // Some websites really have a second one that belongs to them.
    let last = '';
    await go(['pay.localhost'], ({ text }) => { last = text; return text.includes('Another website') ? 'done' : press(text, 'Pay there'); });
    assert.match(last, /heading "Another website"/);
  } finally { await s.close(); await other.close(); }
});

test('a visitor never looks before the fixes are in, no matter how slow the page is', async () => {
  // Finding the button takes 25 ms, as on a huge page, and the list is drawn again a while after the press.
  const s = await site({ '/': page('<main></main>', { style: '.buy{cursor:pointer;display:block;width:20px;height:20px}', script: `
    const all = Document.prototype.querySelectorAll;
    Document.prototype.querySelectorAll = function (q) { if (/buy/.test(q)) for (const t = performance.now(); performance.now() - t < 25;); return all.call(this, q); };
    const draw = (n) => { document.querySelector('main').innerHTML = '<h3>Green tea</h3><span class="buy"></span><p>' + n + ' in the cart</p>'; };
    document.addEventListener('click', (e) => { if (e.target.matches('.buy')) setTimeout(draw, 400, 1); });
    draw(0);` }) });
  const { tasks: [task] } = complete({ site: s.url, tasks: [{ goal: 'Put the tea into the cart', done: { text: '1 in the cart' } }] });
  const views = [];
  const ai = scripted(({ text }) => { views.push(text); return text.includes('1 in the cart') ? 'done' : `click ${/button "Put Green tea[^\n]*\[ref=(\d+)\]/.exec(text)?.[1]}`; });
  try {
    const r = await visit({ browser: await browser(), app: { config: {}, use: (job) => job(s.url) }, task, ai, fixes: [{ find: '.buy', set: { role: 'button', 'aria-label': 'Put {text:h3} into the cart' } }] });
    assert.deepEqual([r.ok, views.length], [true, 2]);
    for (const v of views) assert.match(v, /button "Put Green tea into the cart"/);
  } finally { await s.close(); }
});

test('an AI that does not answer is no fault of the website', async () => {
  const s = await site({ '/': page('<p>Thank you</p>') });
  const app = { config: {}, use: (job) => job(s.url) };
  const { tasks: [task] } = complete({ site: s.url, tasks: [TASK] });
  let n = 0;
  try {
    const r = await visit({ browser: await browser(), app, task, ai: scripted(() => { if (n++ < 2) throw new Error('overloaded'); return 'done'; }) });
    assert.deepEqual([r.ok, n], [true, 3]);
    await assert.rejects(visit({ browser: await browser(), app, task, ai: scripted(() => { throw new Error('no money left'); }) }), /does not answer: .*no money left/);
  } finally { await s.close(); }
});
