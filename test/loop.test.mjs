/** All of it together, on the small shop: visitors try, the fixer writes, new visitors try again. The AIs follow a script. */
import assert from 'node:assert/strict';
import { mkdtemp, readFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { complete } from '../src/config.js';
import { check, improve } from '../src/loop.js';
import { save } from '../src/report.js';
import { ADD, DEMO, GIFT, goes, HEART, MORE, SAVE, TAPE, WRAP, wrote } from './shop.mjs';
import { browser, scripted } from './site.mjs';

const config = (more = {}) => complete({ serve: 'node shop.mjs --port {port}', model: 'visitor', fixer: 'fixer', judge: 'judge', tries: 2, parallel: 8, tasks: [SAVE, GIFT, TAPE], ...more }, { dir: DEMO });

/** All the AIs of one run. `fixer`: gets the question, returns the patch. */
function minds(fixer, checker = () => ({ wrong: [] })) {
  const visitor = (model) => scripted(({ text }) => goes(text), model);
  const ai = { visitor: visitor('visitor'), other: visitor('other'), fixer: scripted(fixer, 'fixer'), judge: scripted(checker, 'judge') };
  return { ai, make: (name) => ai[name] };
}

test('visitors get stuck, the fixer repairs it, and also what it never heard of works afterwards', async () => {
  const { ai, make } = minds(({ text }) => {
    if (!text.startsWith('YOUR PATCH')) return { drop: [], fixes: [HEART, { ...WRAP, set: { ...WRAP.set, 'aria-checked': '{is:.hot}' } }, MORE, ADD].map(wrote) };
    const wrong = Number(/fix (\d+): aria-checked is "false" every single time/.exec(text)[1]);
    return { drop: [wrong], fixes: [wrote(WRAP)] };
  });
  const events = [];
  const r = await improve(config({ also: ['other'] }), { make, browser: await browser(), pictures: null, on: (what, d) => events.push([what, d]) });
  const n = (c) => [c.before.ok, c.before.tries, c.after.ok, c.after.tries];
  assert.deepEqual([n(r.all), n(r.hold), n(r.also[0].all)], [[0, 6, 6, 6], [0, 2, 2, 2], [0, 6, 6, 6]]);
  assert.ok(r.all.chance < 0.05, String(r.all.chance));
  assert.deepEqual(r.rounds.map(({ ok, tries, fixes, kept }) => ({ ok, tries, fixes, kept })), [{ ok: 4, tries: 4, fixes: 4, kept: true }]);
  assert.deepEqual(r.fixes.map((f) => f.find).sort(), [HEART.find, MORE.find, WRAP.find, ADD.find].sort());
  assert.equal(r.fixes.find((f) => f.find === WRAP.find).set['aria-checked'], '{is:.on}');
  assert.deepEqual([r.dropped, r.models], [[], { visitor: 'visitor', fixer: 'fixer', judge: 'judge' }]);
  // Which fix was used how often. The one on the hearts by the two tries of "save".
  assert.deepEqual(Object.fromEntries(r.fixes.map((f, i) => [f.find, r.named[i].used])), { [HEART.find]: 2, [WRAP.find]: 2, [MORE.find]: 2, [ADD.find]: 0 });
  assert.ok(r.safe.pages >= 2 && r.safe.axe.after < r.safe.axe.before, JSON.stringify(r.safe));
  assert.ok(r.spent.calls > 30 && r.spent.cost > 0.03, JSON.stringify(r.spent));

  // The fixer was asked twice, and neither it nor the truth check ever heard of the task that was kept back.
  assert.equal(ai.fixer.seen.length, 2);
  const told = [...ai.fixer.seen, ...ai.judge.seen].map((q) => q.system + q.text).join('\n');
  assert.match(told, /WANTED: Save the iron-on patch for later\./);
  assert.ok(!/four rolls/.test(told));
  assert.deepEqual(events.filter(([w]) => w !== 'visit').map(([w, d]) => (d?.phase ? `${w} ${d.phase}` : w)), ['tour before', 'toured before', 'probing', 'probed', 'writing', 'checked', 'repairing', 'checked', 'tour round 1', 'toured round 1', 'round', 'safe', 'tour after', 'toured after', 'tour before, other', 'toured before, other', 'tour after, other', 'toured after, other']);
  assert.equal(events.filter(([w]) => w === 'visit').length, 6 + 4 + 6 + 12);

  // The files that come out of it work: next time nothing has to be written any more.
  const dir = await mkdtemp(join(tmpdir(), 'unsnag-test-'));
  try {
    const files = await save(r, { patch: join(dir, 'unsnag.patch.json'), out: join(dir, 'out') });
    const patch = JSON.parse(await readFile(files.patch, 'utf8'));
    assert.deepEqual(patch.proof.tasks, { save: ['0/2', '2/2'], gift: ['0/2', '2/2'], tape: ['0/2', '2/2'] });
    const next = minds(() => { throw new Error('nobody has to write anything'); });
    const again = await improve(config({ tries: 1 }), { make: next.make, browser: await browser(), pictures: null, fixes: patch.fixes });
    assert.deepEqual([n(again.all), again.rounds, again.fixes.length], [[0, 3, 3, 3], [], 4]);

    // Looking after it, with and without the fixes, and when a page has changed.
    const o = { make: next.make, browser: await browser() };
    const fine = await check(config(), patch, o);
    assert.deepEqual(fine.tasks.map((t) => [t.task, t.ok, t.tries.length, t.was, t.lost]), [['save', true, 1, '2/2', false], ['gift', true, 1, '2/2', false], ['tape', true, 1, '2/2', false]]);
    assert.deepEqual([fine.rate, fine.stale], [1, []]);
    // A fix that finds nothing does not mean that the page has changed. Its list may just be empty.
    const none = { page: WRAP.page, find: '.not-there', set: { role: 'button', 'aria-label': 'Remove' } };
    assert.deepEqual((await check(config({ tries: 1, tasks: [GIFT] }), { ...patch, fixes: [...patch.fixes, none] }, o)).stale, []);
    const bare = await check(config(), patch, { ...o, bare: true });
    assert.deepEqual(bare.tasks.map((t) => [t.ok, t.tries.length, t.lost]), [[false, 2, true], [false, 2, true], [false, 2, true]]);
    assert.match(bare.tasks[0].why, /nothing here says what it does/);
    const old = { fixes: [HEART, { ...WRAP, find: '.switch' }, MORE], proof: patch.proof };
    const changed = await check(config({ tries: 1 }), old, o);
    assert.deepEqual(changed.tasks.map((t) => t.ok), [true, false, true]);
    assert.deepEqual(changed.stale.map((s) => [s.fix.find, s.page]), [['.switch', '/bag']]);
  } finally { await rm(dir, { recursive: true, force: true }); }
});

test('fixes that do not help are not kept, and the money runs out in time', async () => {
  const { ai, make } = minds(({ text }) => (text.startsWith('YOUR PATCH') ? { drop: [], fixes: [] } : { drop: [], fixes: [wrote({ ...HEART, set: { ...HEART.set, 'aria-label': 'Heart of {text:h3}' } })] }));
  const small = config({ tries: 1, rounds: 1, tasks: [SAVE] });
  const notes = [];
  const r = await improve(small, { make, browser: await browser(), pictures: null });
  assert.deepEqual([r.rounds.map((x) => x.kept), r.fixes, r.after === r.before, r.hold], [[false], [], true, null]);
  const seen = ai.fixer.seen.length;
  const poor = await improve({ ...small, maxCost: 0.0001 }, { make, browser: await browser(), pictures: null, on: (what, d) => { if (what === 'note') notes.push(d); } });
  assert.deepEqual([poor.rounds, ai.fixer.seen.length - seen], [[], 0]);
  assert.match(notes.join(), /No more rounds: more than \$0\.0001 are spent/);
});

test('a check that proves nothing, and a site that remembers, are found before the numbers are wrong', async () => {
  const { make } = minds(() => ({ drop: [], fixes: [] }));
  const o = { make, browser: await browser(), pictures: null };
  await assert.rejects(improve(config({ tasks: [{ ...SAVE, done: { text: 'Iron-on patch' } }] }), o), /The check of "save" is passed before anybody has done anything\. It asks for something that is always true/);
  // One copy for all: what the first visitor has saved is still there for the second.
  await assert.rejects(check(config({ keep: true, tasks: [SAVE] }), { fixes: [HEART] }, o), /The site keeps what visitors do: "save" is still done when the next one comes/);
});

test('who stops it gets out at once', async () => {
  const ctl = new AbortController();
  const slow = { model: 'slow', ask: ({ signal }) => new Promise((_, no) => { signal.addEventListener('abort', () => no(signal.reason), { once: true }); }) };
  setTimeout(() => ctl.abort(new Error('stopped')), 1200);
  const t0 = performance.now();
  await assert.rejects(improve(config(), { make: () => slow, browser: await browser(), pictures: null, signal: ctl.signal }));
  assert.ok(performance.now() - t0 < 4000, `${Math.round(performance.now() - t0)} ms`);
});
