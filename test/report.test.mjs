/** What people get to see at the end: the page, the list for coding agents, the files. */
import assert from 'node:assert/strict';
import { mkdtemp, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { checked } from '../src/patch.js';
import { briefly, html, markdown, odds, patchOf, replays, save, state } from '../src/report.js';
import { compare } from '../src/stats.js';
import { open } from './site.mjs';

/** Websites write whatever they like, also this. */
const BAD = '<img src=x onerror="window.bad=1">';
const SCRIPT = '</script><script>window.bad=1</script>';

/** One try. `stuck`: how often it pressed something and saw nothing happen. */
function tried(task, ok, steps, { stuck = 0, done = ok, why = ok ? '' : 'it gave up' } = {}) {
  const turns = Array.from({ length: steps }, (_, i) => ({ url: `http://x/item/${i}`, title: 'Item', state: `s${i}`, acts: Math.min(i, stuck), did: [{ ok: true, say: 'clicked it' }], fixes: [] }));
  const acts = Array.from({ length: stuck }, () => ({ cmd: { verb: 'click', i: 1 }, ok: true, idle: true, print: { css: '.heart', name: '', hints: `heart ${BAD}` } }));
  return { task, ok, done, said: ok ? 'done' : 'fail', why, answer: '', model: 'small', steps, turns, acts, used: ok ? [0] : [], spent: { calls: steps, in: 100, out: 10, cost: 0.001 }, ms: 9, trace: { goal: task, model: 'small', ms: 9, steps: turns.map((t) => ({ url: t.url, title: t.title, notes: '[1] Buy', asked: 'x', text: 'click 1', did: t.did, ms: 1, in: 1, out: 1 })), result: { ok, answer: '', url: 'http://x/', turns: steps, actions: 0, spent: { calls: 1, in: 1, out: 1, cost: 0 } } }, broken: '' };
}
const TASKS = [{ name: `Save | ${BAD}`, goal: `Save the "tea" ${SCRIPT}`, done: { text: 'x' } }, { name: 'gift', goal: 'gift', done: { text: 'x' } }, { name: 'kept', goal: 'Find `out`', hold: true, done: { answer: '3' } }];
const FIXES = [
  { page: '/item/*', find: '.heart', set: { role: 'button', 'aria-label': 'Save {text:h3}', 'aria-pressed': '{is:.on}' }, why: `A heart without a name ${BAD}` },
  { find: 'nav > a', set: { 'aria-label': 'Bag' }, why: '' },
];
function result({ fixes = FIXES, more = {} } = {}) {
  const [a, b, c] = TASKS.map((t) => t.name);
  const before = [tried(a, false, 9, { stuck: 3, why: `no "Save" ${BAD}` }), tried(a, true, 7), tried(b, false, 8, { done: true }), tried(b, false, 6), tried(c, true, 5), tried(c, false, 5)];
  const after = fixes.length ? [tried(a, true, 3), tried(a, true, 3), tried(b, true, 2), tried(b, true, 2), tried(c, true, 2), tried(c, false, 4, { why: 'counted wrong' })] : before;
  const kept = (l) => l.filter((v) => v.task === c);
  return {
    date: '2026-12-30T10:00:00.000Z', site: '', models: { visitor: 'small', fixer: `big ${BAD}`, judge: 'big' }, tasks: TASKS, fixes,
    named: fixes.map((f, i) => ({ hits: 4, used: i ? null : 5, examples: i ? [{ path: '/', html: '<a href="/bag">``<b>3</b></a>', set: { 'aria-label': 'Bag' } }] : [{ path: '/item/1', html: `<span class="heart">${BAD}</span>`, set: { role: 'button', 'aria-label': `Save tea ${BAD}`, 'aria-pressed': 'false' } }, { path: '/item/2', html: '<span class="heart on"></span>', set: { role: 'button', 'aria-label': 'Save cake', 'aria-pressed': 'true' } }] })),
    dropped: [{ fix: { find: '.x', set: { role: 'button' } }, why: 'does nothing' }], before, after, all: compare(before, after), hold: compare(kept(before), kept(after)), rounds: [],
    places: [{ page: '/item/*', css: `.heart${BAD}`, name: '', hint: `heart ${BAD}`, count: 3, visits: 2, what: { blind: 2, again: 1 }, tasks: [a] }], proofs: [],
    safe: { pages: 1, pictures: true, axe: { before: 7, after: 2 } }, also: [{ model: `other|${BAD}`, before, after, all: compare(before, after) }], spent: { calls: 1234, in: 1, out: 1, cost: 0.056 }, ms: 100000, ...more,
  };
}

test('luck is said the way people say it', () => {
  assert.match(odds(0.3), /can still be luck: .* 30 times in 100/);
  assert.match(odds(1), /almost always/);
  assert.match(odds(0.049), /about once in 20 times/);
  assert.match(odds(5.4e-6), /about once in 190,000 times/);
  assert.match(odds(1e-12), /practically impossible/);
});

test('the page shows every try, and nothing of a website becomes HTML in it', async () => {
  const r = result();
  const p = await open(html(r, { files: { replays: 'replays.html', list: 'FIXES.md', script: 'unsnag.js' } }));
  try {
    const seen = await p.eval(() => ({
      bad: window.bad, odd: document.querySelectorAll('img, script, iframe, [onerror]').length, title: document.title, h1: document.querySelector('h1').textContent, lead: [...document.querySelectorAll('.lead')].map((e) => e.textContent),
      tries: document.querySelectorAll('.tries .thread').length, loops: [...document.querySelectorAll('.tries .b .thread')].reduce((n, e) => n + (e.getAttribute('d').match(/C/g) || []).length, 0),
      knots: document.querySelectorAll('.tries .knot:not(.hollow)').length, hollow: document.querySelectorAll('.tries .knot.hollow').length, frayed: document.querySelectorAll('.tries .frayed').length,
      heads: [...document.querySelectorAll('h2')].map((e) => e.textContent), links: [...document.querySelectorAll('a')].map((e) => e.getAttribute('href')), text: document.body.textContent, first: document.querySelector('.tries svg').getAttribute('aria-label'),
    }));
    assert.equal(seen.bad, undefined);
    assert.equal(seen.odd, 0);
    assert.equal(seen.h1, 'AI agents now finish 5 of 6 tries. Before the fixes it was 2.');
    assert.match(seen.lead[0], /60 % fewer steps \(40 before, 16 now\)\. This can still be luck/);
    assert.match(seen.lead[1], /On the 1 task that .* never heard of, it went from 1 to 1 of 2\./);
    assert.deepEqual([seen.tries, seen.loops, seen.knots, seen.hollow, seen.frayed], [12, 3, 7, 1, 4]);
    assert.match(seen.first, /^Try 1: not done, 9 steps, stuck 3 times\. no "Save" .*Try 2: done, 7 steps$/);
    assert.deepEqual(seen.heads, ['Tasks the fixer never heard of', 'Where visitors got stuck before', '2 fixes', 'Did anything else change?', 'What to do now']);
    assert.deepEqual(seen.links, ['replays.html', 'FIXES.md']);
    for (const t of [BAD, SCRIPT, '1,234 AI calls, $0.056, 2 minutes', '7 before, 2 with the fixes', '1 page was compared', 'the same picture in Chrome', '1 idea was thrown away', `“Save tea ${BAD}”, “Save cake”`, '5 tries']) assert.ok(seen.text.includes(t), t);
  } finally { await p.close(); }

  const none = html(result({ fixes: [] }));
  assert.match(none, /<h1>AI agents finished 2 of 6 tries\. There was nothing to fix\.<\/h1>/);
  assert.ok(!none.includes('What to do now'));
  assert.ok(!/undefined|NaN/.test(none + html(r)));
});

test('the list for coding agents says what is there and what is missing', () => {
  const m = markdown(result());
  assert.match(m, /## On `\/item\/\*`\n\n- \[ \] A heart without a name .*\n {2}- Element: `\.heart`\n/);
  assert.match(m, /- Give it: `role="button"` `aria-label="Save \{text:h3\}"` `aria-pressed="\{is:\.on\}"`/);
  assert.match(m, /- For example: `role="button" aria-label="Save tea .*` or `role="button" aria-label="Save cake" aria-pressed="true"`/);
  // Text with ` in it needs more of them around it.
  assert.ok(m.includes('- Now: ``` <a href="/bag">``<b>3</b></a> ```'), m);
  assert.match(m, /## On every page\n\n- \[ \] This says too little\./);
});

test('the numbers for scripts and for the page of a run on GitHub', () => {
  const r = result();
  const b = briefly(r);
  assert.deepEqual([b.fixes, b.before, b.after, b.hold.after, b.also[0].after.ok, b.axe], [2, { ok: 2, tries: 6, steps: 40 }, { ok: 5, tries: 6, steps: 16 }, { ok: 1, tries: 2, steps: 6 }, 5, { before: 7, after: 2 }]);
  const s = state(r);
  assert.match(s, /^### Unsnag: 2 → 5 of 6 tries work\n/);
  assert.match(s, /\| Tasks the fixer never saw \| 1 of 2 \| 1 of 2 \| 10 → 6 \|/);
  assert.ok(!s.includes('<img') && s.includes('other\\|&lt;img'), s);
  assert.match(state(result({ fixes: [] })), /2 of 6 tries worked, no fixes/);

  const c = state({ tasks: [{ task: 'a', ok: true, tries: [false, true], steps: 4, why: '', was: '3/3', lost: false }, { task: `b|${BAD}`, ok: false, tries: [false], steps: 9, why: `no\n| button ${BAD}`, was: '3/3', lost: true }, { task: 'c', ok: false, tries: [false], steps: 9, why: 'x', was: '0/3', lost: false }], stale: [{ fix: FIXES[0], page: '/item/1' }], model: 'small' });
  assert.match(c, /^### Unsnag: 1 of 3 tasks work/);
  assert.match(c, /\| ✅ \| a \| 4 \| at try 2 \|\n\| ❌ \| b\\\|&lt;img .*\(3\/3 when the fixes were made\) \|\n\| ➖ \| c \|/);
  assert.match(c, /1 fix finds nothing any more, and something new has no name there: \.heart on \/item\/1/);
  assert.equal(c.split('\n').filter((l) => l.startsWith('| ')).length, 4);
});

test('of every task one hard try before and a good one after are kept for watching', () => {
  const r = result();
  assert.deepEqual(replays(r).map((t) => [t.label.replace(` | ${BAD}`, ''), t.steps.length]), [['Save, before', 9], ['Save, with the fixes', 3], ['gift, before', 8], ['gift, with the fixes', 2], ['kept, before', 5], ['kept, with the fixes', 2]]);
  assert.ok(replays(r, 3000).length < 6);
  assert.equal(replays(result({ fixes: [] })).length, 3);
});

test('all files are written, and the results stay out of the repository', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'unsnag-test-'));
  try {
    const config = { patch: join(dir, 'my.patch.json'), out: join(dir, 'deep', '.unsnag') };
    const files = await save(result(), config);
    assert.deepEqual((await readdir(config.out)).sort(), ['.gitignore', 'FIXES.md', 'replays.html', 'report.html', 'result.json']);
    assert.deepEqual((await readdir(dir)).sort(), ['deep', 'my.patch.json', 'unsnag.js']);
    assert.equal(await readFile(join(config.out, '.gitignore'), 'utf8'), '*\n');
    const patch = checked(JSON.parse(await readFile(files.patch, 'utf8')));
    assert.deepEqual(patch.fixes.map((f) => f.find), ['.heart', 'nav > a']);
    assert.deepEqual([patch.proof.before, patch.proof.after, patch.proof.tasks.gift], [2, 5, ['0/2', '2/2']]);
    assert.deepEqual(patchOf(result()).proof, patch.proof);
    assert.match(await readFile(files.script, 'utf8'), /Save \{text:h3\}/);
    // The long story of every step is in the replays. The numbers stay small.
    const numbers = JSON.parse(await readFile(files.result, 'utf8'));
    assert.deepEqual([numbers.before[0].trace, numbers.before[0].turns, numbers.before[0].stuck.map((x) => x.what)], [undefined, undefined, ['blind', 'blind', 'blind', 'lost']]);
    assert.match(await readFile(files.report, 'utf8'), /href="replays\.html"/);
    assert.ok(!(await readFile(files.replays, 'utf8')).includes('<img src=x'));

    // Somebody who wants to keep the results in the repository can say so, and that stays.
    await writeFile(join(config.out, '.gitignore'), '');
    await save(result(), config);
    assert.equal(await readFile(join(config.out, '.gitignore'), 'utf8'), '');

    const none = { patch: join(dir, 'none', 'unsnag.patch.json'), out: join(dir, 'none') };
    await save(result({ fixes: [] }), none);
    assert.deepEqual((await readdir(none.out)).sort(), ['.gitignore', 'FIXES.md', 'replays.html', 'report.html', 'result.json']);
  } finally { await rm(dir, { recursive: true, force: true }); }
});
