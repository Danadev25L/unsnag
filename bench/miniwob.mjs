/**
 * Unsnag on MiniWoB++, a benchmark made by other people: more than a hundred small pages with one task each.
 *
 *   git clone --depth 1 https://github.com/Farama-Foundation/miniwob-plusplus
 *   node bench/miniwob.mjs miniwob-plusplus/miniwob/html
 *
 * 1. A visitor tries every page twice. Only pages where it fails at least once go on, the others need no help.
 * 2. Unsnag works on each of these pages as if it were a website of its own. A seed decides what a page shows
 *    and what the task is. The fixer gets two seeds of a page, and two others are kept from it.
 * 3. New visitors give the final numbers, with all four seeds, also on the pages without a fix.
 *
 * Every page is written down as soon as it is finished. The same command goes on where the last one was stopped,
 * and when everything is there, it only prints the result.
 *
 * --out <folder>, --parallel <n> questions to the AI at the same time, --pages <a,b,c> (instead of step 1), --rounds <n>, --model <name>
 */
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { extname, join, normalize, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { Browser, makeAI } from 'pacenote';
import { sideBySide } from '../src/app.js';
import { painter } from '../src/safe.js';
import { TYPES } from '../src/static.js';
import { compare, complete, Crew, improve, minds, odds, save } from '../src/index.js';

const stop = (why) => { console.error(why); process.exit(2); };
const options = () => {
  try { return parseArgs({ allowPositionals: true, options: { out: { type: 'string', default: 'miniwob-results' }, parallel: { type: 'string', default: '6' }, pages: { type: 'string' }, rounds: { type: 'string', default: '3' }, model: { type: 'string' } } }); } catch (e) { return stop(e.message); }
};
const { values: v, positionals: [dir] } = options();
const number = (k, least) => { const n = Number(v[k]); if (!Number.isInteger(n) || n < least) stop(`--${k} needs a whole number from ${least} on, not "${v[k]}"`); return n; };
if (!dir || !existsSync(join(dir, 'miniwob'))) stop('Which folder? For example: node bench/miniwob.mjs miniwob-plusplus/miniwob/html');
const [parallel, rounds] = [number('parallel', 1), number('rounds', 0)];
const every = readdirSync(join(dir, 'miniwob')).filter((f) => f.endsWith('.html')).map((f) => f.slice(0, -5)).sort();
const names = v.pages ? [...new Set(v.pages.split(',').map((n) => n.trim()).filter(Boolean))] : every;
const odd = names.filter((n) => !every.includes(n));
if (odd.length) stop(`There is no page ${odd.join(', ')}.`);
/** Seeds for the first look, for the fixer, and the ones that are kept from it. */
const [LOOK, KNOWN, HELD] = [[101, 102], [1, 2], [3, 4]];

// ---------------------------------------------------------------------- the pages

/** The page starts by itself, there is no clock, and at the end it says that it is over, but not how it went. */
const START = `<style>#reward-display, #click-canvas { display: none !important }</style><script>
addEventListener('load', function go() {
  if (!WOB_TASK_READY || !core.cover_div) return setTimeout(go, 20);
  const end = core.endEpisode;
  core.endEpisode = (reward, ...rest) => {
    if (window.outcome !== undefined) return;
    window.outcome = reward;
    end(reward, ...rest);
    setTimeout(() => { document.body.textContent = 'The task is over.'; });
  };
  core.EPISODE_MAX_TIME = 2e9;
  Math.seedrandom(new URLSearchParams(location.search).get('seed') || '1');
  core.startEpisodeReal();
  const goal = core.getUtterance();
  window.goal = typeof goal === 'string' ? goal : goal.utterance;
});
</script>`;
const server = createServer(async (q, r) => {
  const path = normalize(decodeURIComponent(q.url.split('?')[0])).replace(/^(\.\.[/\\])+/, '');
  const data = await readFile(join(dir, path)).catch(() => null);
  if (!data) { r.writeHead(404).end('not here'); return; }
  r.writeHead(200, { 'content-type': TYPES[extname(path)] || 'application/octet-stream' }).end(extname(path) === '.html' ? data.toString().replace(/<\/body>/i, () => `${START}</body>`) : data);
});
await new Promise((ok) => { server.listen(0, '127.0.0.1', ok); });
const site = `http://127.0.0.1:${server.address().port}`;

/** A page is there after a fifth of a second. A few never are, because they go round in circles in Lightpanda. */
const inTime = (job, ms = 10000) => { let clock; return Promise.race([job, new Promise((_, no) => { clock = setTimeout(no, ms, new Error('too slow')); })]).finally(() => clearTimeout(clock)); };

/** Opens the page with every seed and reads what the task is. Nothing if it does not start. */
async function tasks(browser, name, seeds, held = []) {
  const list = [];
  for (const seed of [...seeds, ...held]) {
    const start = `/miniwob/${name}.html?seed=${seed}`;
    const page = await browser.newPage();
    const goal = await inTime(page.goto(site + start).then(() => page.eval('window.goal || ""'))).catch(() => '');
    if (!goal) return null;
    await page.close();
    list.push({ name: `${name} ${seed}`, start, goal, done: { js: 'window.outcome > 0' }, ...(held.includes(seed) ? { hold: true } : {}) });
  }
  return list;
}

// -------------------------------------------------------------------- what is kept

const out = resolve(v.out);
const at = (...path) => join(out, ...path);
const read = (path) => { try { return JSON.parse(readFileSync(path, 'utf8')); } catch { return null; } };
/** First next to it, then in its place. So the file is whole, no matter when the run is stopped. */
const write = (path, data) => { writeFileSync(`${path}.new`, `${JSON.stringify(data, null, 1)}\n`); renameSync(`${path}.new`, path); };

mkdirSync(out, { recursive: true });
const settings = { ...minds({ model: v.model }), rounds };
const run = read(at('run.json')) || { settings, calls: 0, cost: 0, ms: 0 };
if (JSON.stringify(run.settings) !== JSON.stringify(settings)) stop(`${v.out} was made with other settings (${JSON.stringify(run.settings)}). Take another folder: --out <folder>`);
/** What the first look gave, page by page. */
const screen = read(at('screen.json')) || {};
const result = (name) => read(at('pages', name, 'result.json'));
let clock = Date.now();
/** Written down with every answer, so that a page that was not finished counts too. */
const pay = (a) => { run.calls++; run.cost += a.cost; run.ms += Date.now() - clock; clock = Date.now(); write(at('run.json'), run); return a; };

// ------------------------------------------------------------------------- the work

/** At most `parallel` questions at the same time, however many pages are worked on. */
const line = [];
let free = parallel;
async function turn(job) {
  if (free) free--; else await new Promise((ok) => { line.push(ok); });
  try { return await job(); } finally { if (line.length) line.shift()(); else free++; }
}
const make = (model, o) => { const ai = makeAI(model, o); return { ...ai, ask: (q) => turn(() => ai.ask(q).then(pay)) }; };

const config = (name, list) => complete({ site, tasks: list, tries: 1, rounds, parallel: 4, steps: 12, ...(v.model ? { model: v.model } : {}), patch: 'unsnag.patch.json', out: '.' }, { dir: at('pages', name) });
const good = (visits) => visits.filter((x) => x.ok).length;
const steps = (visits) => visits.reduce((n, x) => n + x.steps, 0);
const many = (n, one, more = `${one}s`) => `${n.toLocaleString('en-US')} ${n === 1 ? one : more}`;

/** Pages that could not be finished, and why. The next run tries them again. */
const failed = new Map();
/** Three in a row that fail are no matter of the pages. Then something bigger is wrong, such as an AI that does not answer. */
let bad = 0;

/**
 * Does the pages side by side, each in a browser of its own, so that a page that goes round in circles holds up
 * nobody else. One that does not start gets a second chance when all the others are done, and then it is alone.
 */
async function each(list, what, job) {
  let n = 0;
  const late = [];
  const one = async (name, last) => {
    if (bad >= 3) return;
    let browser;
    try {
      browser = await Browser.launch({ browser: 'lightpanda' });
      const said = await job(browser, name, last);
      if (!said) { late.push(name); return; }
      failed.delete(name);
      bad = 0;
      console.error(`${what} ${++n} of ${list.length}  ${name}: ${said}`);
    } catch (e) {
      failed.set(name, e.message);
      bad++;
      console.error(`${what} ${++n} of ${list.length}  ${name}: not finished. ${e.message}`);
    } finally { await browser?.close(); }
  };
  await sideBySide(list.map((name) => () => one(name, false)), parallel);
  for (const name of late.splice(0)) await one(name, true);
}

/** The first look: is there any trouble with this page at all? */
async function look(browser, name, last) {
  const list = await tasks(browser, name, LOOK);
  if (!list && !last) return '';
  if (!list) screen[name] = { starts: false };
  else {
    const crew = await Crew.open(config(name, list), { browser, make });
    const visits = await crew.tour({ phase: 'first look', tasks: list });
    screen[name] = { starts: true, tries: visits.map(({ task, ok, why, steps: used, answer }) => ({ task, ok, why, steps: used, answer })) };
  }
  write(at('screen.json'), screen);
  return list ? `${good(screen[name].tries)} of ${LOOK.length}` : 'does not start';
}

/** Unsnag on one page. */
async function work(browser, name, last) {
  const list = await tasks(browser, name, KNOWN, HELD);
  if (!list && !last) return '';
  if (!list) throw new Error('it does not start');
  const c = config(name, list);
  const r = await improve(c, { browser, pictures, make });
  if (!r.fixes.length) {
    // Nothing is different now, but luck goes both ways. Without new visitors here, only the lucky pages would get a second chance.
    const crew = await Crew.open(c, { browser, make });
    r.after = await crew.tour({ phase: 'after', tasks: list });
    const held = (visits) => visits.filter((x) => list.some((t) => t.hold && t.name === x.task));
    Object.assign(r, { all: compare(r.before, r.after), hold: compare(held(r.before), held(r.after)) });
    for (const k in r.spent) r.spent[k] += crew.spent[k];
  }
  await save(r, c);
  return `${good(r.before)} → ${good(r.after)} of ${list.length}, ${steps(r.before)} → ${steps(r.after)} steps, ${many(r.fixes.length, 'fix', 'fixes')}, $${r.spent.cost.toFixed(2)}`;
}

if (!v.pages) await each(names.filter((n) => !screen[n]), 'First look', look);
const pages = v.pages ? names : names.filter((n) => screen[n]?.tries?.some((t) => !t.ok));
const todo = pages.filter((n) => !result(n));
const pictures = todo.length ? await painter() : null;
await each(todo, 'Page', work);
await pictures?.close();
server.close();
server.closeAllConnections();

// ----------------------------------------------------------------------- the result

const done = pages.map((name) => ({ name, ...result(name) })).filter((p) => p.after);
const held = new Set(done.flatMap((p) => p.tasks.filter((t) => t.hold).map((t) => t.name)));
const both = (want) => { const [b, a] = ['before', 'after'].map((k) => done.flatMap((p) => p[k]).filter((x) => want(held.has(x.task)))); return compare(b, a); };
const [known, hold, all] = [both((h) => !h), both((h) => h), both(() => true)];
const list = done.map((p) => ({ page: p.name, before: good(p.before), after: good(p.after), tries: p.after.length, steps: [steps(p.before), steps(p.after)], fixes: p.fixes.length }));
const tried = names.filter((n) => screen[n]?.starts);
const dead = names.filter((n) => screen[n]?.starts === false);
const missing = [...new Set([...(v.pages ? [] : names.filter((n) => !screen[n])), ...pages.filter((n) => !done.some((p) => p.name === n))])];
const count = list.reduce((n, p) => n + p.fixes, 0);

const table = (rows) => {
  const wide = rows[0].map((_, i) => Math.max(...rows.map((r) => r[i].length)));
  const row = (cells) => `| ${cells.map((c, i) => c.padEnd(wide[i])).join(' | ')} |`;
  return [row(rows[0]), `|${wide.map((w) => '-'.repeat(w + 2)).join('|')}|`, ...rows.slice(1).map(row)].join('\n');
};
const side = (name, c) => [name, `${c.before.ok} of ${c.before.tries}`, `${c.after.ok} of ${c.after.tries}`, `${c.before.steps} → ${c.after.steps}`];
const group = (title, some) => `${title} (${some.length}): ${some.map((p) => `${p.page}${p.fixes ? '' : '*'} ${p.before} → ${p.after}`).join(', ') || 'none'}`;

console.log(`\nMiniWoB++. Visitor: ${settings.model}. Fixes by ${settings.fixer}, checked by ${settings.judge}.\n`);
if (v.pages) console.log(`${many(pages.length, 'page')}, chosen by hand.`);
else {
  console.log(table([['Pages', ''], [`tried, ${LOOK.length} tries each`, `${tried.length}`], ['without trouble, every try worked', `${tried.length - pages.length}`], ['with trouble, at least one try failed', `${pages.length}`], ['left out, they do not start in Lightpanda', `${dead.length}`]]));
  if (dead.length) console.log(`\nLeft out: ${dead.join(', ')}`);
}
if (done.length) {
  console.log(`\n${table([[`${KNOWN.length + HELD.length} new tries on ${v.pages ? 'each page' : 'each page with trouble'}`, 'Before', 'With the fixes', 'Steps'], side('Seeds the fixer knew', known), side('Seeds it never saw', hold), side('All', all)])}`);
  console.log(`\nAll seeds: ${odds(all.chance)}\nOnly the seeds it never saw: ${odds(hold.chance)}`);
  console.log(`\n${many(count, 'fix', 'fixes')} on ${list.filter((p) => p.fixes).length} of ${many(done.length, 'page')}. ${many(run.calls, 'AI call')}, $${run.cost.toFixed(2)}, ${many(Math.round(run.ms / 60000), 'minute')}.`);
  console.log(`\nTries that worked, page by page:\n${[group('Better', list.filter((p) => p.after > p.before)), group('The same', list.filter((p) => p.after === p.before)), group('Worse', list.filter((p) => p.after < p.before))].join('\n')}`);
  if (list.some((p) => !p.fixes)) console.log('* no fix was found, so every difference there is luck');
}
write(at('result.json'), { date: new Date().toISOString(), settings, chosen: Boolean(v.pages), pages: { tried: tried.length, calm: v.pages ? 0 : tried.length - pages.length, trouble: pages.length, dead }, known, hold, all, fixes: count, calls: run.calls, cost: run.cost, ms: run.ms, list, missing });
if (missing.length) {
  console.log(`\nNot finished (${missing.length}): ${missing.map((n) => `${n}${failed.has(n) ? ` (${failed.get(n).slice(0, 120)})` : ''}`).join(', ')}\nThe same command goes on with them.`);
  process.exitCode = 1;
}
