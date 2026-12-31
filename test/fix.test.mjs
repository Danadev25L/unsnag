/** From being stuck to a checked fix: snags, trying things out, writing, and throwing away what is not good. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { complete } from '../src/config.js';
import { choose, review, truth, write } from '../src/fix.js';
import { changes, probe, proofText, ways } from '../src/probe.js';
import { painter, rules, sameLook } from '../src/safe.js';
import { places, snagsOf, story } from '../src/snags.js';
import { States } from '../src/states.js';
import { visit } from '../src/visit.js';
import { browser, page, scripted, site } from './site.mjs';

const ICON = (d) => `<svg viewBox="0 0 9 9"><path d="${d}"/></svg>`;
const card = (name) => `<div class="card"><h3>${name}</h3><span class="heart">${ICON('M1 1h7')}</span><button class="add">${ICON('M4 1v7')}</button></div>`;
/** Hearts are switches, and only their color says so. The buttons have no names. */
const TEA = page(`<h1>Tea</h1><nav><a href="/about">${ICON('M2 2l5 5')}</a></nav>${card('Green tea')}${card('Black tea')}<p>Nothing in the cart</p><button class="del">${ICON('M1 8h7')}</button>`, {
  title: 'Tea shop',
  style: '.heart,.add{cursor:pointer;display:inline-block;width:20px;height:20px}.heart.on{color:red}',
  script: `document.addEventListener('click', (e) => { const h = e.target.closest('.heart'), a = e.target.closest('.add'), d = e.target.closest('.del'); if (h) h.classList.toggle('on'); if (a) document.querySelector('p').textContent = a.closest('.card').querySelector('h3').textContent + ' is in the cart'; if (d) fetch('/clear', { method: 'DELETE' }); });`,
});
const SITE = { '/': TEA, '/about': page('<h1>About us</h1><a href="/">Tea</a>', { title: 'About' }), 'DELETE /clear': 'ok' };
const ADD = { page: '/', find: '.add', set: { 'aria-label': 'Put {text:h3} into the cart' }, why: 'A cart without a name' };
const HEART = { page: '/', find: '.heart', set: { role: 'button', 'aria-label': 'Remember {text:h3}', 'aria-pressed': '{is:.on}' }, why: 'A heart without a name' };
/** As the AI writes it. */
const wrote = ({ page: p = '*', find, set, why = '' }) => ({ page: p, find, set: Object.entries(set).map(([attribute, value]) => ({ attribute, value })), why });

/** Lets a scripted visitor onto the site, and keeps what it saw. */
async function trip(s, script, { goal = 'Put the green tea into the cart', done = { text: 'Green tea is in the cart' }, steps } = {}) {
  const states = new States();
  const app = { config: {}, use: (job) => job(s.url) };
  const [task] = complete({ site: s.url, tasks: [{ name: 'tea', goal, done }] }).tasks;
  const v = await visit({ browser: await browser(), app, states, task, ai: scripted(script), judge: scripted(() => ({ ok: true, why: '' })), steps });
  return { states, app, v };
}
/** Boxes have a ref too. What can be pressed shows a hand. */
const ref = (text, line) => new RegExp(`${line}[^\\n]*\\[ref=(\\d+)\\]${/generic/.test(line) ? ' \\[cursor=pointer\\]' : ''}`).exec(text)[1];
/** Presses the heart twice, because nothing in the text tells that it worked, and then takes the button. */
const curious = () => { let n = 0; return ({ text }) => [() => `click ${ref(text, '- generic')}`, () => `click ${ref(text, '- generic')}`, () => `click ${ref(text, '- button')}`, () => 'done it is in the cart'][Math.min(n++, 3)](); };

test('where visitors got stuck can be seen from what they did', () => {
  const act = (verb, css, { idle = false, ok = true } = {}) => ({ cmd: { verb, i: 1 }, ok, idle, print: { css, name: '', hints: 'heart' } });
  const turn = (state, acts, did = [{ i: 1, ok: true, say: 'clicked it' }]) => ({ url: `http://x/item/${state}?a=1`, title: '', state: String(state), acts, did, fixes: [] });
  const v = { task: 'a', ok: false, done: false, said: 'done', why: 'nothing was saved', steps: 5, turns: [turn(1, 0), turn(1, 1), turn(1, 2), turn(1, 3), turn(2, 3, [{ ok: false, say: 'there is no "Save"' }])], acts: [act('click', '.h:nth-of-type(1)', { idle: true }), act('click', '.h:nth-of-type(1)', { idle: true }), act('click', '.h:nth-of-type(1)', { idle: true })] };
  assert.deepEqual(snagsOf(v).map((s) => [s.what, s.turn]), [['blind', 0], ['blind', 1], ['again', 2], ['circles', 3], ['missed', 4], ['believed', 4]]);
  const end = (o) => snagsOf({ ...v, turns: [turn(1, 0)], acts: [], ...o }).map((s) => s.what);
  assert.deepEqual([end({ ok: true }), end({ done: true }), end({ said: 'fail', why: 'I do not know' }), end({ said: 'fail', why: 'not finished after 20 steps' })], [[], ['unsure'], ['lost'], ['late']]);

  // The same thing in another row, or for another product, is the same place.
  const w = { ...v, task: 'b', turns: [{ ...turn(1, 0), url: 'http://x/item/77' }], acts: [act('click', '.h:nth-of-type(9)', { idle: true })] };
  const [worst] = places([v, w]);
  assert.deepEqual([worst.page, worst.css, worst.visits, worst.count, worst.what, worst.tasks, worst.hint], ['/item/*', '.h', 2, 4, { blind: 3, again: 1 }, ['a', 'b'], 'heart']);
  assert.match(story(v, 'Save it'), /^WANTED: Save it\n- on \/item\/1\?a=1: clicked it \{\.h:nth-of-type\(1\) "heart"\} \(3 times\)[\s\S]*It failed: nothing was saved$/);
});

test('what is unclear is pressed in a copy, and what happens is written down', async () => {
  const s = await site(SITE);
  try {
    const { states, app, v } = await trip(s, curious());
    assert.deepEqual([v.ok, v.steps, snagsOf(v).map((x) => x.what)], [true, 4, ['blind', 'blind']]);
    // Three different pages were seen: as it is, with a red heart, and with something in the cart. The shortest way to each is known.
    assert.deepEqual([...ways([v]).values()].map((w) => w.acts.length).sort(), [0, 1, 3]);
    const o = { browser: await browser(), app, states, visits: [v] };
    const proofs = await probe(o);
    const of = (find) => proofs.filter((p) => p.html.includes(find));
    assert.deepEqual([of('heart').length, of('add').length, of('/about').length], [2, 2, 1]);
    assert.equal(of('heart')[0].again, 'back');
    assert.match(of('heart')[0].changed[0], /heart.*heart on/s);
    assert.deepEqual([of('add')[0].again, of('add')[0].to], ['nothing', '']);
    assert.match(proofText(of('add')[0]), /pressing it again changes nothing more/);
    assert.equal(of('/about')[0].to, '/about "About"');
    assert.deepEqual(of('del')[0].sent, ['DELETE /clear']);
    assert.match(proofText(of('del')[0]), /pressing it sends DELETE \/clear/);
    // The page right after it is kept, as if somebody had been there.
    assert.match(states.get(of('heart')[0].state).html, /heart on/);
    // What is known already is not tried again.
    assert.equal((await probe({ ...o, known: proofs })).length, 0);
  } finally { await s.close(); }
});

test('a control that leads to another website says so, and nobody goes on there', async () => {
  const calls = [];
  const other = await site({ '*': (req) => { calls.push(req.url); return page('<button class="go">Buy</button>'); } });
  const away = other.url.replace('127.0.0.1', 'pay.localhost');
  const s = await site({ '/': page(`<a href="${away}/link" class="out">${ICON('M1 1h7')}</a><button class="go" onclick="location.href='${away}/'">${ICON('M4 1v7')}</button><p>Shop</p>`) });
  try {
    const { states, app, v } = await trip({ url: s.url.replace('127.0.0.1', 'shop.localhost') }, () => 'done', { done: { text: 'Shop' } });
    const kept = states.all.size;
    const proofs = await probe({ browser: await browser(), app, states, visits: [v] });
    const host = new URL(away).host;
    assert.deepEqual(proofs.map((p) => [p.to, p.again, p.sent]).sort(), [[`another website, ${host}/`, '', []], [`another website, ${host}/link`, '', []]]);
    assert.match(proofText(proofs[0]), /pressing it opens another website, pay\.localhost/);
    assert.ok(!calls.includes('/link'));
    assert.equal(states.all.size, kept);
  } finally { await s.close(); await other.close(); }
});

test('two lists of lines show what is different', () => {
  const c = changes(['<body>', ' <p>one', ' <p>two'], ['<body>', ' <p>one', ' <p>three', ' <b>new']);
  assert.ok(c.some((x) => /two/.test(x) && /three/.test(x)) || (c.some((x) => /two/.test(x)) && c.some((x) => /three/.test(x))), c.join('\n'));
  assert.ok(c.some((x) => /new/.test(x)));
  assert.deepEqual(changes(['a', 'b'], ['a', 'b']), []);
});

test('every mistake in a patch is found and said exactly', async () => {
  const s = await site(SITE);
  try {
    const { states } = await trip(s, curious());
    const pages = [...states.all.values()];
    const say = async (fixes, o) => { const r = await review(await browser(), pages, fixes, o); return { ...r, text: r.notes.map((n) => `${n.fix} ${n.hard ? '!' : '?'} ${n.text}`).join('\n') }; };
    const good = await say([ADD, HEART]);
    assert.equal(good.text, '');
    assert.deepEqual(good.hits, [6, 6]);
    // The examples are as different as they can be: another row, and a heart that is on.
    assert.deepEqual(good.samples.map((x) => [x.set['aria-label'], x.set['aria-pressed'], x.near]), [['Put Green tea into the cart', undefined, 'Green tea'], ['Put Black tea into the cart', undefined, 'Black tea'], ['Remember Green tea', 'false', 'Green tea'], ['Remember Green tea', 'true', 'Green tea'], ['Remember Black tea', 'false', 'Black tea']]);
    // What still has no name: the link with a picture, and the button to delete.
    assert.deepEqual(good.open.map((o) => /\/about|del/.exec(o.text)[0]).sort(), ['/about', 'del']);
    // The kept page is the one of the website, without the fix.
    assert.ok(!good.samples.some((x) => /aria-label|role=/.test(x.html)));

    const no = async (fix, re, o) => assert.match((await say([fix], o)).text, re);
    await no({ find: '.buy', set: { role: 'button' } }, /^0 ! "\.buy" finds nothing on 3 pages that were looked at/);
    await no({ page: '/cart', find: '.add', set: { 'aria-label': 'Add' } }, /^0 ! no page \/cart was seen\. The pages are \//);
    await no({ find: '.add', set: { onclick: 'x' } }, /^0 ! "onclick" may not be set/);
    await no({ find: '.add[', set: { 'aria-label': 'Add' } }, /^0 !/);
    await no({ ...HEART, set: { ...HEART.set, 'aria-pressed': '{is:.hot}' } }, /^0 ! aria-pressed is "false" every single time, on 6 elements on 3 pages/);
    await no({ find: '.add', set: { 'aria-label': 'Add to the cart' } }, /^0 \? 2 different things on one page are all called "Add to the cart"/);
    await no({ find: '.add', set: { 'aria-label': 'Buy {text:h3} for Ada' } }, /^0 ! "Ada" is only in one of the tasks/, { goals: { x: 'Buy a present for Ada' } });
    // A word of the task that stands on the page is fine.
    assert.equal((await say([{ find: '.add', set: { 'aria-label': 'Put Green or other tea into the cart: {text:h3}' } }], { goals: { x: 'Buy the Green tea' } })).text, '');
    assert.match((await say([ADD, { find: '.card .add', set: { 'aria-label': 'Take {text:h3}' } }])).text, /^0 ! later fixes in the list set the same things/);
  } finally { await s.close(); }
});

test('the fixer is told what is wrong, repairs it, and what it cannot repair goes', async () => {
  const s = await site(SITE);
  try {
    const b = await browser();
    const { states, app, v } = await trip(s, curious());
    const proofs = await probe({ browser: b, app, states, visits: [v] });
    const lie = { page: '/', find: '.del', set: { 'aria-label': 'Show more' }, why: 'x' };
    const checker = scripted(({ text }) => ({ wrong: [...text.matchAll(/^(\d+)\. (?:(?!^\d+\.)[\s\S])*?="Show more"/gm)].map((m) => ({ number: Number(m[1]), why: 'it deletes the cart' })) }));
    const events = [];
    const go = (fixer, more = {}) => write({ browser: b, states, visits: [v], goals: { tea: 'Put the green tea into the cart' }, proofs, ai: fixer, checker, on: (what, d) => events.push([what, d]), ...more });

    const clever = scripted(({ text }) => {
      if (!text.startsWith('YOUR PATCH')) return { drop: [], fixes: [ADD, { ...HEART, set: { ...HEART.set, 'aria-pressed': '{is:.hot}' } }, lie].map(wrote) };
      // It has to know which number is wrong and why.
      const heart = Number(/fix (\d+): aria-pressed is "false" every single time/.exec(text)[1]);
      const del = Number(/fix (\d+): "Show more" is not true for .*it deletes the cart/.exec(text)[1]);
      return { drop: [heart, del], fixes: [wrote(HEART), wrote({ page: '/', find: 'nav a', set: { 'aria-label': 'About us' } })] };
    });
    const r = await go(clever);
    assert.deepEqual(r.fixes.map((f) => f.find), ['.add', '.heart', 'nav a']);
    assert.equal(r.fixes[1].set['aria-pressed'], '{is:.on}');
    assert.deepEqual([r.dropped, clever.seen.length, checker.seen.length], [[], 2, 2]);
    assert.ok(r.axe.after < r.axe.before, JSON.stringify(r.axe));
    assert.deepEqual(events.filter(([w]) => w !== 'writing').map(([w]) => w), ['checked', 'repairing', 'checked']);
    // What it was given: the HTML with the pictures described, what an agent sees, what was tried out, and how the visit went.
    const [{ system, text }] = clever.seen;
    assert.match(system, /======== PAGE \/ /);
    assert.match(system, /class="heart" ~ref=\d+/);
    const heart = /class="heart" ~ref=(\d+)/.exec(system)[1];
    assert.match(system, new RegExp(`- generic \\[~ref=${heart}\\] \\[cursor=pointer\\]`));
    assert.match(system, /pressing it again takes it all back: it is a switch/);
    assert.match(text, /WANTED: Put the green tea into the cart/);
    assert.match(clever.seen[1].text, /THESE STILL HAVE NO NAME OR ROLE[\s\S]*about/);

    // Somebody who does not listen: what is wrong is thrown away after two chances, the rest stays.
    const deaf = scripted(({ text }) => (text.startsWith('YOUR PATCH') ? { drop: [], fixes: [] } : { drop: [], fixes: [ADD, lie, { ...HEART, set: { ...HEART.set, 'aria-pressed': '{is:.hot}' } }, { find: '.nothing', set: { role: 'button' } }].map(wrote) }));
    const d = await go(deaf);
    assert.equal(deaf.seen.length, 3);
    // Only the state was wrong with the heart, so its name stays.
    assert.deepEqual(d.fixes.map((f) => [f.find, Object.keys(f.set)]), [['.add', ['aria-label']], ['.heart', ['role', 'aria-label']]]);
    assert.deepEqual(d.dropped.map((x) => x.fix.find), ['.del', '.nothing']);
    assert.match(d.dropped[0].why, /it deletes the cart/);

    // Going on with a patch: it can be asked to drop something, and a new fix for the same place takes over the old one.
    const next = scripted(({ text }) => { assert.match(text, /THE FIXES THERE ARE NOW[\s\S]*1\. .*\.add[\s\S]*2\. .*\.heart/); return { drop: [2], fixes: [wrote({ ...ADD, set: { 'aria-label': 'Buy {text:h3}' } })] }; });
    const n = await go(next, { fixes: [ADD, HEART], tries: 0 });
    assert.deepEqual(n.fixes.map((f) => [f.find, f.set['aria-label']]), [['.add', 'Buy {text:h3}']]);
  } finally { await s.close(); }
});

test('nobody notices a fix, and no rule for accessible websites is broken', async () => {
  const s = await site({ '/': page(`<h1>Tea</h1><main>${card('Green tea')}</main>`, { title: 'Tea', style: '.heart{cursor:pointer}[aria-label]:hover::after{content:attr(aria-label)}.heart[role=button]{outline:1px solid}', script: "document.querySelector('.heart').onclick = () => {}" }) });
  try {
    const b = await browser();
    const { states } = await trip(s, () => 'fail no');
    const pages = [...states.all.values()];
    // Many sites show the hidden name under the mouse. Then a fix is not hidden any more.
    const seen = await sameLook(b, pages, [ADD, { find: '.heart', set: { role: 'switch', 'aria-checked': '{is:.on}' } }]);
    assert.deepEqual(seen.map((n) => n.fix), [0]);
    assert.match(seen[0].text, /people would notice it on \/: the style rule "\[aria-label\]:hover::after" reacts to it/);
    assert.deepEqual((await sameLook(b, pages, [{ find: 'h3', set: { 'aria-level': '2' } }, { find: '.heart', set: { role: 'button' } }])).map((n) => n.fix), [1]);
    assert.deepEqual(await sameLook(b, pages, []), []);

    const bad = await rules(b, pages, [ADD, { find: '.heart', set: { role: 'checkbox', 'aria-label': 'Remember {text:h3}' } }]);
    assert.deepEqual([...new Set(bad.notes.map((n) => n.fix))], [1], JSON.stringify(bad.notes));
    assert.match(bad.notes[0].text, /aria-required-attr/);
    const good = await rules(b, pages, [ADD]);
    assert.deepEqual([good.notes, good.after < good.before], [[], true]);
  } finally { await s.close(); }
});

test('the text of a picture is not taken for a change of the page', async (t) => {
  const pictures = await painter();
  if (!pictures) { t.skip('needs Chrome'); return; }
  const s = await site({ '/': page(`<h1>Tea</h1><main><a href="/green"><img src="/green.png"></a><p>Green tea, <b class="new">new</b></p></main>`, { title: 'Tea' }) });
  try {
    const { states } = await trip(s, () => 'fail no');
    const pages = [...states.all.values()];
    const text = { find: 'img', set: { alt: 'A cup of green tea' } };
    assert.deepEqual(await sameLook(await browser(), pages, [text], { pictures }), []);
    // The fixes were really there when the page was painted.
    const [alt] = await States.open(pictures, pages, (p) => p.eval(() => { const i = document.querySelector('img'); return [i.alt, i.complete && i.naturalWidth]; }), { fixes: [text] });
    assert.deepEqual(alt, ['A cup of green tea', 1]);
  } finally { await s.close(); await pictures.close(); }
});

test('of many pages of one kind the ones with something new are taken', () => {
  const s = (html, seen) => ({ html, seen });
  const all = [s('<p class="a">', 1), s('<p class="a"><p class="b">', 9), s('<p class="a"><p class="b">x', 5), s('<p class="a"><p class="menu"><p class="open">', 1), s('<p class="c">', 1)];
  assert.deepEqual(choose(all).map((x) => all.indexOf(x)), [1, 3, 4]);
  assert.equal(choose(all, 1).length, 2);
});

test('nothing is asked when there is nothing to check', async () => {
  const ai = scripted(() => { throw new Error('asked'); });
  assert.deepEqual(await truth(ai, [], [], [], () => { throw new Error('asked'); }), []);
});
