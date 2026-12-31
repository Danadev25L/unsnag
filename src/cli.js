/** The command `unsnag`. Results go to stdout, everything else to stderr. */
import { existsSync, readFileSync } from 'node:fs';
import { appendFile, cp, mkdir, writeFile } from 'node:fs/promises';
import { basename, dirname, join, relative, resolve } from 'node:path';
import { createInterface } from 'node:readline/promises';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';
import { Browser, connect as attach, FAST, STRONG, usable } from 'pacenote';
import { App } from './app.js';
import { apply } from './apply.js';
import { complete, loadConfig, minds } from './config.js';
import { draft, written } from './init.js';
import { check, improve } from './loop.js';
import { serve as connect } from './mcp.js';
import { build, checked, same } from './patch.js';
import { fresh, serve } from './proxy.js';
import { block, briefly, near, odds, save, state } from './report.js';
import { scan, UNCLEAR } from './scan.js';
import { guess, source, tryOut } from './source.js';

const HELP = `Unsnag, a website that fixes itself for AI agents

  unsnag scan <site>      what AI agents cannot make sense of. Free, without an AI, takes seconds
  unsnag init <site>      an AI writes down what people do on your site, and proves every task once
  unsnag                  all of it: AI agents try, what stops them gets fixed, new ones try again
  unsnag check            only tries. Says when something does not work any more
  unsnag serve [site]     shows the site with the fixes in it. No file is changed
  unsnag apply <folder>   writes the fixes into HTML files. Only shows them without --write
  unsnag build            makes unsnag.js again after you have changed unsnag.patch.json by hand
  unsnag demo             all of it on a small shop, to see what happens
  unsnag mcp              for Claude Code, Codex, Cursor and other AI programs that build websites
  unsnag setup            connects Unsnag with these programs on this computer. Only some: unsnag setup codex

<site> is an address, a folder with finished files, or the command that starts your site,
in quotes: "npm run dev -- --port {port}". Without it, unsnag.json says which site it is.

Options
  --task <name>          only the tasks with this in their name
  --tries <n>            tries per task                          (3)
  --rounds <n>           how often the fixes may be improved     (3)
  --parallel <n>         visitors at the same time               (6)
  --max-cost <dollars>   starts no new round when this is used up
  --fresh                forgets the fixes from last time
  --model <name>         the AI that visits                      (${FAST})
  --fixer <name>         the AI that writes the fixes            (${STRONG})
  --judge <name>         the AI that reads the results           (${STRONG})
                         also openai:<model>, gemini:<model>, openrouter:<model>, ollama:<model>, custom:<model>
  --also <names>         more AIs that visit before and after, to see if the fixes help them too
  --browser <name>       lightpanda (default) or chrome
  --live                 allows a public website. Buttons that pay, delete or send are left alone

  --count <n>            init: how many tasks to think of        (12)
  --pages <n>            init, scan: how many pages to look at   (8, 12)
  --max <n>              scan: exit code 1 if more things than that are unclear
  --min <percent>        check: exit code 1 if fewer tasks than that work
  --bare                 scan, check: without the fixes
  --fix                  check: looks for new fixes at once if something does not work any more
  --port <n>             serve: where to show the site           (4400)
  --write                apply: really does it
  --print                setup: only shows how to do it by hand
  --remove               setup: takes it out again
  --npx                  setup: the programs start it with npx, not from where it is now

  --config <file>        unsnag.json
  --patch <file>         unsnag.patch.json
  --yes                  does not ask before it goes on
  --json                 prints the result as JSON
  --quiet                prints only the result

Exit codes: 0 done, 1 check or scan found something, 2 it could not be done
`;

const OPTIONS = {
  task: { type: 'string', short: 't', multiple: true }, tries: { type: 'string' }, rounds: { type: 'string' }, parallel: { type: 'string', short: 'p' }, 'max-cost': { type: 'string' }, fresh: { type: 'boolean' },
  model: { type: 'string', short: 'm' }, fixer: { type: 'string' }, judge: { type: 'string' }, also: { type: 'string', multiple: true }, browser: { type: 'string', short: 'b' }, live: { type: 'boolean' },
  count: { type: 'string' }, pages: { type: 'string' }, max: { type: 'string' }, min: { type: 'string' }, bare: { type: 'boolean' }, fix: { type: 'boolean' }, port: { type: 'string' }, write: { type: 'boolean', short: 'w' },
  print: { type: 'boolean' }, remove: { type: 'boolean' }, npx: { type: 'boolean' },
  config: { type: 'string', short: 'c' }, patch: { type: 'string' }, yes: { type: 'boolean', short: 'y' }, json: { type: 'boolean' }, quiet: { type: 'boolean', short: 'q' }, help: { type: 'boolean', short: 'h' }, version: { type: 'boolean', short: 'v' },
};
const WORDS = new Set(['scan', 'init', 'run', 'check', 'serve', 'apply', 'build', 'demo', 'mcp', 'setup', 'help']);
const SCHEMA = 'https://unpkg.com/unsnag/schema.json';

class Usage extends Error {}
const err = process.stderr;
const paint = (to) => (n, t) => (to.isTTY && !process.env.NO_COLOR ? `\x1b[${n}m${t}\x1b[0m` : t);
const [color, ink] = [paint(err), paint(process.stdout)];
const dim = (t) => color(2, t);
const say = (t) => err.write(`${t}\n`);
const print = (t) => process.stdout.write(`${t}\n`);
const cut = (s, n) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);
const few = (n, one, many = `${one}s`) => `${n.toLocaleString('en-US')} ${n === 1 ? one : many}`;
const words = (list) => (list || []).flatMap((x) => x.split(',')).map((x) => x.trim()).filter(Boolean);
/** A number from the command line. `whole`: no fractions. */
function number(v, name, { least = 1, most = Infinity, whole = true } = {}) {
  if (v === undefined) return undefined;
  const n = v.trim() ? Number(v) : NaN;
  if (!(n >= least && n <= most) || (whole && !Number.isInteger(n))) throw new Usage(`--${name} needs a ${whole ? 'whole ' : ''}number${most < Infinity ? ` from ${least} to ${most}` : least ? ` from ${least} on` : ''}, not "${v}"`);
  return n;
}
const data = (path) => { try { return JSON.parse(readFileSync(path, 'utf8')); } catch (e) { throw new Error(`${near(path)} cannot be read: ${e.message}`); } };
const person = () => Boolean(process.stdin.isTTY && err.isTTY);
async function question(text) {
  const r = createInterface({ input: process.stdin, output: err });
  r.on('SIGINT', () => { say(''); process.exit(130); });
  try { return (await r.question(text)).trim(); } finally { r.close(); }
}
const agrees = async (text, v) => v.yes || (person() && /^(y(es)?)?$/i.test(await question(`${text} [Y/n] `)));
const cost = ({ calls, cost: c }, ms) => `${few(calls, 'AI call')}${c ? `, $${c < 0.1 ? c.toFixed(3) : c.toFixed(2)}` : ''}, ${ms < 90000 ? `${Math.round(ms / 1000)} seconds` : `${Math.round(ms / 60000)} minutes`}`;

/** Tells what happens while it happens. Lines only grow to the right, so it reads the same in a terminal and in a log. */
function follow(quiet) {
  if (quiet) return () => {};
  let open = false;
  const line = (t) => { err.write(`${open ? '\n' : ''}${t}\n`); open = false; };
  const begin = (t) => { err.write(`${open ? '\n' : ''}${t}`); open = true; };
  const end = (t) => { err.write(`${t}\n`); open = false; };
  const name = (s) => `${`${s[0].toUpperCase()}${s.slice(1)}`.padEnd(9)} `;
  const mark = (ok) => (ok ? color(32, '✓') : color(31, '✕'));
  return (what, d) => {
    if (what === 'note') line(dim(d));
    if (what === 'looked') line(dim(`Looked at ${few(d.pages.length, 'page')}: ${cut(d.pages.join(' '), 90)}`));
    if (what === 'drafted') line(d.again ? `${few(d.tasks.length, 'task')} corrected. Trying ${d.tasks.length === 1 ? 'it' : 'them'} again.` : `${few(d.tasks.length, 'task')} written down. Trying each of them.`);
    if (what === 'tried') line(`  ${mark(d.ok)} ${d.task}${d.why ? dim(`: ${cut(d.why.replace(/\s+/g, ' '), 110)}`) : ''}`);
    if (what === 'tour') begin(name(d.phase));
    if (what === 'visit') { if (!open) begin(name(' ')); err.write(mark(d.ok)); }
    if (what === 'toured') end(` ${d.ok} of ${d.tries}${dim(`, ${few(d.steps, 'step')}`)}`);
    if (what === 'probing') begin(dim('Pressing what was not clear, on copies of the pages… '));
    if (what === 'probed') end(dim(few(d.controls, 'thing')));
    if (what === 'writing') begin(dim(`Writing fixes for ${few(d.pages.length, 'kind')} of pages… `));
    if (what === 'checked') end(dim(`${few(d.fixes, 'fix', 'fixes')}${d.notes.length ? `, ${few(d.notes.length, 'thing')} wrong with them` : ', all fine'}`));
    if (what === 'repairing') begin(dim('Repairing them… '));
    if (what === 'round') line(dim(d.kept ? 'That is better, so these fixes are kept.' : 'That is not better, so the fixes before stay.'));
    if (what === 'safe' && d.pages) line(dim(`${few(d.pages, 'page')} look the same as before. Accessibility errors on them: ${d.axe.before} → ${d.axe.after}`));
  };
}

// ----------------------------------------------------------------- what is asked for

const file = (v) => resolve(v.config || 'unsnag.json');

/** What the options change in unsnag.json. Only what was really given. */
function over(v) {
  const o = {
    model: v.model, fixer: v.fixer, judge: v.judge, also: v.also && words(v.also), browser: v.browser, tries: number(v.tries, 'tries'), rounds: number(v.rounds, 'rounds', { least: 0 }), parallel: number(v.parallel, 'parallel'),
    maxCost: number(v['max-cost'], 'max-cost', { least: 0, whole: false }), patch: v.patch && resolve(v.patch),
  };
  return Object.fromEntries(Object.entries(o).filter(([, x]) => x !== undefined));
}

/** The site somebody has typed in. A single word that is nothing we know is a typing mistake, and no command to run. */
async function named(text) {
  const s = await source(text);
  if (s.serve === text.trim() && /^[\w-]+$/.test(s.serve)) throw new Usage(`There is no command "${text}", and no folder with this name.`);
  return s;
}

/** unsnag.json with the options of this call. A site that was given counts more than the one in the file. */
async function settings(text, v, more = {}) {
  const at = text ? await named(text) : undefined;
  const from = at && { ...at, ...(at.folder ? { folder: resolve(at.folder) } : {}), ...(at.serve ? { cwd: resolve(at.cwd || '.') } : {}) };
  const config = await loadConfig(near(file(v)), { over: over(v), from, live: v.live, ...more });
  const want = words(v.task);
  if (want.length) {
    const hit = (w) => { const l = w.toLowerCase(); const exact = config.tasks.filter((t) => t.name.toLowerCase() === l); return exact.length ? exact : config.tasks.filter((t) => t.name.toLowerCase().includes(l)); };
    const none = want.find((w) => !hit(w).length);
    if (none) throw new Usage(`No task is called "${none}". There are: ${config.tasks.map((t) => t.name).join(', ')}`);
    config.tasks = config.tasks.filter((t) => want.some((w) => hit(w).includes(t)));
  }
  return config;
}

/** Can all the AIs be asked? Better to find out before anything is started. */
function brains(config) {
  const no = [...Object.values(minds(config)), ...config.also].find((m) => !usable(m));
  if (!no) return;
  const [, kind] = /^(\w+):/.exec(no) || [];
  if (kind) throw new Error(kind === 'custom' ? `${no} needs PACENOTE_BASE_URL, the address of your server.` : `${no} needs a key in ${kind.toUpperCase()}_API_KEY.`);
  throw new Error('This needs an AI. Sign in with `ant auth login`, or set ANTHROPIC_API_KEY, or install Claude Code, or take another one, such as --model ollama:<name>.\nWithout an AI there is: unsnag scan');
}

const patchAt = (path) => { const p = data(path); try { return checked(p); } catch (e) { throw new Error(`${near(path)}: ${e.message}`); } };
/** The fixes there are, or none. */
const fixesAt = (path) => (existsSync(path) ? patchAt(path) : { fixes: [] });
const needed = (path) => { if (!existsSync(path)) throw new Usage(`There is no ${near(path)} yet. \`unsnag\` makes it.`); return patchAt(path); };

/** On GitHub, the result stands on the page of the run. */
const onGitHub = async (text) => { if (process.env.GITHUB_STEP_SUMMARY) await appendFile(process.env.GITHUB_STEP_SUMMARY, `${text}\n\n`); };
/** The same change is not worth a new pull request. */
const alike = (a, b) => a.length === b.length && a.every((f, i) => same(f, b[i]));

// ----------------------------------------------------------------------- commands

async function first(text, v, { on, signal }) {
  const own = !text && !existsSync(file(v));
  const config = text ? { ...await named(text), browser: v.browser } : own ? null : await loadConfig(near(file(v)), { over: over(v), live: true });
  if (!config) { const g = await guess('.'); throw new Usage(`Which site? For example: unsnag scan ${g ? g.folder || `"${g.serve}"` : 'localhost:3000'}`); }
  // The fixes belong to the site in unsnag.json. For another one they have to be asked for.
  const path = v.patch ? resolve(v.patch) : config.patch;
  const { fixes } = v.bare || !path ? { fixes: [] } : v.patch ? needed(path) : fixesAt(path);
  const max = number(v.max, 'max', { least: 0 });
  const t0 = Date.now();
  const r = await scan(config, { fixes, pages: number(v.pages, 'pages') || 12, signal, on });
  if (v.json) print(JSON.stringify(r, null, 2)); else print(unclear(r));
  await onGitHub(`### Unsnag: ${r.clear} of ${few(r.controls, 'thing says what it is', 'things say what they are')}\n\n${block(unclear(r))}`);
  if (!v.quiet) say(dim(`\n${few(r.pages.length, 'page')}${fixes.length ? ` with ${few(fixes.length, 'fix', 'fixes')}` : ''}, ${((Date.now() - t0) / 1000).toFixed(1)} seconds. Whether this really stops anybody is what \`unsnag${text || !config.tasks?.length ? ` init${text ? ` ${/\s/.test(text) ? `"${text}"` : text}` : ''}` : ''}\` finds out.`));
  return max !== undefined && r.controls - r.clear > max ? 1 : 0;
}

/** The result of a scan, the worst first. */
function unclear(r) {
  const n = r.controls - r.clear;
  if (!r.controls) return 'There is nothing to click or to fill in. If there should be, try it with --browser chrome.';
  if (!n) return r.controls === 1 ? 'The only thing one can click or fill in says what it is.' : `All ${r.controls} things one can click or fill in say what they are.`;
  const wide = Math.max(80, process.stdout.columns || 120);
  const out = [r.controls === 1 ? 'The only thing one can click or fill in does not say what it is:' : `${r.clear} of ${r.controls} things one can click or fill in say what they are (${Math.floor((r.clear / r.controls) * 100)} %). The others:`];
  for (const [what, title] of Object.entries(UNCLEAR)) {
    const list = r.findings.filter((f) => f.what === what);
    if (!list.length) continue;
    out.push('', ink(1, title[0].toUpperCase() + title.slice(1)));
    for (const f of list.slice(0, 8)) {
      const left = `${String(f.count).padStart(5)} × ${cut(`${f.find}${what === 'sign' || (what !== 'role' && f.name) ? `  “${f.name}”` : ''}`, 44).padEnd(44)}  ${cut(`${f.pages[0]}${f.pages.length > 1 ? ` and ${f.pages.length - 1} more` : ''}`, 24).padEnd(24)}`;
      out.push(`${left}  ${ink(2, cut(f.html.replace(/\s+/g, ' '), wide - left.length - 3))}`);
    }
    if (list.length > 8) out.push(ink(2, `        and ${list.length - 8} more kinds, --json shows all`));
  }
  return out.join('\n');
}

/** Finds out how the site is started, lets an AI write the tasks, and keeps them in unsnag.json. */
async function begin(text, v, { on, signal }) {
  const path = file(v);
  const dir = dirname(path);
  const { tasks: known = [], ...rest } = existsSync(path) ? data(path) : {};
  let at = text ? await named(text) : null;
  if (!at && !rest.site && !rest.serve && !rest.folder) {
    const g = await guess('.');
    const idea = g && (g.serve || g.folder);
    const said = person() ? await question(`Where is your site? An address, a folder, or the command that starts it.${idea ? `\nEnter takes: ${idea}` : ''}\n> `) : '';
    if (!said && !(person() && g)) throw new Usage(`Which site? For example: unsnag init ${g ? g.folder || `"${g.serve}"` : 'localhost:3000'}`);
    at = said ? await named(said) : g;
  }
  if (at) {
    // Paths in the file are seen from where the file is.
    const seen = (p) => relative(dir, resolve(p)) || '.';
    for (const k of ['site', 'serve', 'folder', 'keep', 'cwd']) delete rest[k];
    if (at.folder) at.folder = seen(at.folder);
    if (at.serve && seen(at.cwd || '.') !== '.') at.cwd = seen(at.cwd || '.');
  }
  const chosen = over(v);
  if (chosen.patch) chosen.patch = relative(dir, chosen.patch);
  const set = { $schema: SCHEMA, ...at, ...rest, ...chosen };
  let config = complete({ ...set, tasks: known }, { dir, live: v.live });
  brains(config);

  if (config.serve && !config.site && !config.keep) {
    if (!v.quiet) say(dim(`Starting the site: ${config.serve}`));
    const { two, ms, why } = await tryOut(config);
    if (!two) {
      set.keep = true;
      config = complete({ ...set, tasks: known }, { dir, live: v.live });
      on('note', `Only one copy of it can run at a time (${cut(why.split('\n').at(-1), 120)}). So the visitors share it and come one after the other.`);
    } else if (ms > 4000) on('note', `One copy takes ${Math.round(ms / 1000)} seconds to start, and every visitor gets a new one. A finished build would be faster, if you have one.`);
  } else if (config.site && !config.reset) on('note', 'All visitors share this one site. If it remembers what they do, say in unsnag.json how to put it back ("reset"), or how to start copies of it ("serve").');

  const t0 = Date.now();
  const r = await draft(config, { on, signal, count: number(v.count, 'count') || 12, pages: number(v.pages, 'pages') || 8 });
  if (!r.tasks.length && !known.length) throw new Error(`No task could be proven, so there is nothing to test with.\n${r.dropped.map((d) => `  ${d.task.name}: ${d.why}`).join('\n')}\nYou can write tasks into ${near(path)} by hand.`);
  await mkdir(dir, { recursive: true });
  await writeFile(path, written(set, [...known, ...r.tasks]));
  if (v.json) print(JSON.stringify({ config: path, tasks: r.tasks, dropped: r.dropped, spent: r.spent, ms: Date.now() - t0 }, null, 2));
  else {
    const wide = Math.min(24, Math.max(...r.tasks.map((t) => t.name.length), 0));
    print(`\n${few(r.tasks.length, `${known.length ? 'new ' : ''}task`)} in ${near(path)}. An AI has done each of them once, and the check at the end was right:\n${r.tasks.map((t) => `  ${cut(t.name, wide).padEnd(wide)} ${t.hold ? '*' : ' '} ${t.goal}`).join('\n')}`);
    if (r.tasks.some((t) => t.hold)) print('\n* kept back: the AI that writes the fixes never sees it');
    if (r.dropped.length) print(`\nLeft out, because nobody could do them or the check was wrong:\n${r.dropped.map((d) => `  ${d.task.name}: ${cut(d.why.replace(/\s+/g, ' '), 140)}`).join('\n')}`);
  }
  if (!v.quiet) say(dim(`\n${cost(r.spent, Date.now() - t0)}`));
  return r.tasks.length + known.length;
}

/** What came out, in a few lines. */
function outcome(r, config, files, old) {
  const { before, after } = r.all;
  const fewer = after.ok >= before.ok && before.steps > after.steps ? `, with ${Math.round((1 - after.steps / before.steps) * 100)} % fewer steps` : '';
  if (!r.fixes.length) {
    const none = before.ok === before.tries ? `All ${before.tries} tries worked. There is nothing to fix.` : `${before.ok} of ${before.tries} tries worked, and no fix made it better. ${near(files.report)} shows where they got stuck.`;
    return `${none}${old ? `\nWithout ${near(config.patch)} the site does just as well, so you can delete it, and unsnag.js.` : ''}`;
  }
  const out = [`${ink(1, `${before.ok} of ${before.tries} tries worked before, ${after.ok} of ${after.tries} with the fixes`)}${fewer}.`];
  if (r.hold) out.push(`Tasks the fixer never saw: ${r.hold.before.ok} of ${r.hold.before.tries} before, ${r.hold.after.ok} of ${r.hold.after.tries} with the fixes.`);
  for (const m of r.also) out.push(`${m.model}: ${m.all.before.ok} of ${m.all.before.tries} before, ${m.all.after.ok} of ${m.all.after.tries} with the fixes.`);
  if (after.ok > before.ok) out.push(odds(r.all.chance));
  const list = [[files.patch, `${few(r.fixes.length, 'fix', 'fixes')}, to read and to keep`], [files.script, `the same for your website: <script src="/${basename(files.script)}"></script>, first in the head of every page`], [files.report, 'what happened, step by step'], [files.list, 'the fixes as a list for your source code, or for your coding agent']];
  const wide = Math.max(...list.map(([f]) => near(f).length));
  out.push('', ...list.map(([f, what]) => `  ${near(f).padEnd(wide)}  ${ink(2, what)}`), '', 'See it: unsnag serve. Look after it: unsnag check');
  return out.join('\n');
}

async function everything(text, v, { on, signal }) {
  if (!existsSync(file(v))) {
    if (!text && !v.config) { say('There is no unsnag.json here yet.\n\n  unsnag scan <site>   a first look, free and without an AI\n  unsnag init <site>   an AI writes down what people do on your site\n  unsnag demo          shows all of it on a small shop\n\nSee: unsnag --help'); return 2; }
    if (!text) throw new Usage(`There is no ${v.config}.`);
    await begin(text, v, { on, signal });
    if (!(await agrees(`\nNow AI agents try these tasks, before and after the fixes. With Claude that costs about one dollar and takes around ten minutes. Go on?`, v))) { say('Read the tasks, change what is not right, and then run: unsnag'); return 0; }
    text = '';
  }
  const config = await settings(text, v);
  if (!config.tasks.length) throw new Usage(`There are no tasks in ${near(file(v))} yet. \`unsnag init\` writes them.`);
  brains(config);
  const { r, files } = await mend(config, v, { on, signal });
  if (v.json) print(JSON.stringify({ ...briefly(r), files }, null, 2));
  return 0;
}

/**
 * Tries, fixes, tries again, and keeps what came out.
 * @param {string[]} [lost] tasks that worked before. If they still do not, that must not be forgotten
 */
async function mend(config, v, { on, signal }, lost = []) {
  const old = v.fresh ? [] : fixesAt(config.patch).fixes;
  // With only some of the tasks, the fixes for the whole site must not be replaced.
  if (v.task) config.patch = join(config.out, basename(config.patch));
  const { model, fixer } = minds(config);
  if (!v.quiet) say(dim(`${few(config.tasks.length, 'task')}, ${few(config.tries, 'try', 'tries')} each. ${model} visits, ${fixer} writes the fixes.`));
  const r = await improve(config, { on, signal, fixes: old.length ? old : undefined });
  const works = (name) => { const { after } = r.all.tasks.find((t) => t.task === name); return after.filter(Boolean).length * 2 >= after.length; };
  r.lost = Object.fromEntries(lost.filter((t) => !works(t.task)).map((t) => [t.task, t.was]));
  const files = await save(r, config);
  if (!v.json) print(`\n${outcome(r, config, files, old.length > 0 && !v.task)}`);
  if (v.task && r.fixes.length && !v.quiet) say(dim('Only some tasks were tried, so the fixes for the whole site stay as they were.'));
  if (!v.quiet) say(dim(`\n${cost(r.spent, r.ms)}`));
  await onGitHub(state(r));
  return { r, files, changed: r.fixes.length > 0 && !alike(r.fixes, old), rate: r.tasks.filter((t) => works(t.name)).length / r.tasks.length };
}

async function look(text, v, { on, signal }) {
  const config = await settings(text, v);
  if (!config.tasks.length) throw new Usage(`There are no tasks in ${near(file(v))} yet. \`unsnag init\` writes them.`);
  const min = number(v.min, 'min', { least: 0, most: 100, whole: false });
  brains(config);
  const patch = fixesAt(config.patch);
  const t0 = Date.now();
  const r = await check(config, patch, { bare: v.bare, on, signal });
  const lost = r.tasks.filter((t) => t.lost);
  let bad = min === undefined ? lost.length > 0 : r.rate * 100 < min;
  const again = v.fix && !v.bare && (bad || r.stale.length > 0);
  const said = { ok: !bad, rate: r.rate, tasks: r.tasks, stale: r.stale, model: r.model, spent: r.spent, ms: Date.now() - t0 };
  if (!v.json) {
    const wide = Math.min(30, Math.max(...r.tasks.map((t) => t.task.length)));
    const row = (t) => `${t.ok ? ink(32, '✓') : t.lost ? ink(31, '✕') : ink(33, '–')} ${cut(t.task, wide).padEnd(wide)}  ${t.ok ? ink(2, `${few(t.steps, 'step')}${t.tries.length > 1 ? `, at try ${t.tries.length}` : ''}`) : `${cut(t.why, 100)}${t.was ? ink(2, `  (${t.was} when the fixes were made)`) : ''}`}`;
    print(`${r.tasks.map(row).join('\n')}\n\n${r.tasks.filter((t) => t.ok).length} of ${few(r.tasks.length, 'task works', 'tasks work')} with ${r.model}${lost.length && patch.proof ? `. ${lost.length} worked before and ${lost.length === 1 ? 'does' : 'do'} not any more${again ? '' : '. `unsnag` looks for new fixes'}` : ''}.`);
    if (r.stale.length) print(`${few(r.stale.length, 'fix finds', 'fixes find')} nothing any more, and something new has no name there, so the page has changed:\n${r.stale.map((s) => `  ${s.fix.find}  on ${s.page}`).join('\n')}`);
  }
  if (!v.quiet) say(dim(`\n${cost(r.spent, Date.now() - t0)}`));
  await onGitHub(state(r));
  if (again) {
    if (!v.quiet) say(`\n${bad ? 'Something does not work any more' : 'The site has changed'}, so new fixes are looked for.`);
    const m = await mend(config, v, { on, signal }, lost);
    bad = min === undefined ? Object.keys(m.r.lost).length > 0 : m.rate * 100 < min;
    if (bad && !v.quiet) say(min === undefined ? `Still not working: ${Object.keys(m.r.lost).join(', ')}` : `Only ${Math.floor(m.rate * 100)} % of the tasks work.`);
    Object.assign(said, { ok: !bad, fixed: { changed: m.changed, still: Object.keys(m.r.lost), ...briefly(m.r), files: m.files } });
  }
  if (v.json) print(JSON.stringify(said, null, 2));
  return bad ? 1 : 0;
}

/** Shows the site with the fixes until somebody presses Ctrl+C. */
async function show(text, v, { signal }) {
  const config = text ? { ...await named(text), cwd: process.cwd() } : await loadConfig(near(file(v)), { over: over(v), live: true });
  if (text && config.serve) config.cwd = resolve((await named(text)).cwd || '.');
  const path = v.patch ? resolve(v.patch) : config.patch || resolve('unsnag.patch.json');
  const { fixes } = needed(path);
  const port = number(v.port, 'port', { most: 65535 });
  const app = new App({ cwd: process.cwd(), ...config, keep: true, reset: '' });
  try {
    await app.use(async (site) => {
      const given = new URL(site);
      const open = (at) => serve(given.origin, { script: fresh(path, say), port: at, on: (_, t) => say(dim(t)) });
      // If nobody has asked for a certain port, any other will do.
      const s = await open(port || 4400).catch((e) => { if (port) throw e; return open(0); });
      print(`${s.url}${given.pathname === '/' ? '' : given.pathname}`);
      if (!v.quiet) say(dim(`This is ${given.origin} with ${few(fixes.length, 'fix', 'fixes')} from ${near(path)}. If you change that file, reload the page.\nunsnag.check() in the browser console shows what every fix does. Ctrl+C ends it.`));
      if (!signal.aborted) await new Promise((ok) => signal.addEventListener('abort', ok, { once: true }));
      await s.close();
    });
  } finally { await app.close(); }
  return 0;
}

async function put(folder, v) {
  if (!folder) throw new Usage('Which folder? For example: unsnag apply dist');
  if (!existsSync(folder)) throw new Usage(`There is no folder ${folder}.`);
  const path = v.patch ? resolve(v.patch) : existsSync(file(v)) ? (await loadConfig(near(file(v)), { live: true })).patch : resolve('unsnag.patch.json');
  const { fixes } = needed(path);
  const browser = await Browser.launch({ browser: v.browser, say });
  let r;
  try { r = await apply(resolve(folder), fixes, { browser, write: v.write }); } finally { await browser.close(); }
  const n = r.files.reduce((a, f) => a + f.changes.length, 0);
  if (v.json) { print(JSON.stringify({ written: Boolean(v.write), files: r.files.map(({ file: f, changes }) => ({ file: f, changes })), odd: r.odd, left: r.left, unused: r.unused }, null, 2)); return 0; }
  for (const f of r.files) {
    print(ink(1, f.file));
    const all = [...Map.groupBy(f.changes, (c) => c.at).values()];
    for (const list of all.slice(0, 20)) print(`${String(list[0].line).padStart(6)}  ${ink(2, cut(list[0].tag, 60))}  ${list.map((c) => `${c.attr}="${cut(c.now, 80)}"${c.was === null ? '' : ink(2, ` instead of "${cut(c.was, 40)}"`)}`).join(' ')}`);
    if (all.length > 20) print(ink(2, `        and ${few(all.length - 20, 'more tag')}`));
  }
  print(`${n ? '\n' : ''}${few(n, 'change')} in ${few(r.files.length, 'file')}${n ? (v.write ? ', all written.' : '. Nothing is written yet, --write does it.') : '.'}`);
  if (r.left.length) print(`${few(r.left.length, 'fix', 'fixes')} cannot stand in a file, because ${r.left.length === 1 ? 'it follows' : 'they follow'} what happens on the page, such as "switched on". ${r.left.length === 1 ? 'It stays' : 'They stay'} with unsnag.js.`);
  if (r.unused.length) print(`${few(r.unused.length, 'fix fits', 'fixes fit')} nothing in these files, often because a script makes these parts: ${cut(r.unused.map((f) => f.find).join(', '), 200)}`);
  if (r.odd.length) print(`Not read, because ${r.odd.length === 1 ? 'it is' : 'they are'} not UTF-8: ${r.odd.join(', ')}`);
  return 0;
}

async function make(v) {
  const path = v.patch ? resolve(v.patch) : existsSync(file(v)) ? (await loadConfig(near(file(v)), { live: true })).patch : resolve('unsnag.patch.json');
  const patch = needed(path);
  const script = join(dirname(path), 'unsnag.js');
  const code = build(patch);
  await writeFile(script, code);
  print(`${near(script)} has ${few(patch.fixes.length, 'fix', 'fixes')} and ${(code.length / 1024).toFixed(1)} KB. \`unsnag check\` tries them.`);
  return 0;
}

/** The small shop, in a folder of its own. */
async function demo(v, more) {
  const to = resolve('unsnag-demo');
  const from = fileURLToPath(new URL('../demo', import.meta.url));
  if (!existsSync(join(to, 'unsnag.json'))) await cp(from, to, { recursive: true, errorOnExist: true, force: false });
  say(`${near(to)} has a small shop in it. It looks fine, but it was built without a thought for anybody who cannot see it.\nTo open it yourself: node ${near(join(to, 'shop.mjs'))}\n`);
  if (!(await agrees('AI agents try 15 tasks there, three times each, before and after the fixes. With Claude that costs about $1 and takes 10 minutes. Start?', v))) { say(`Whenever you like: cd ${near(to)} && unsnag`); return 0; }
  return everything('', { ...v, config: join(to, 'unsnag.json') }, more);
}

/** Pacenote knows how to tell the AI programs about a server. */
async function setup(only, v) {
  const { ok } = await attach({
    name: 'unsnag', title: 'Unsnag', bin: fileURLToPath(new URL('../bin/unsnag.js', import.meta.url)), only, print: v.print, remove: v.remove, yes: v.yes, npx: v.npx,
    say: v.print ? print : say, ask: person() ? question : undefined, example: 'use unsnag to check my website on http://localhost:3000',
  });
  return ok ? 0 : 2;
}

/** @param {string[]} argv @returns {Promise<number>} the exit code */
export async function main(argv) {
  let v;
  let rest;
  try { ({ values: v, positionals: rest } = parseArgs({ args: argv, options: OPTIONS, allowPositionals: true })); } catch (e) { say(`${e.message.split('. To specify')[0]}\nSee: unsnag --help`); return 2; }
  if (v.version) { print(JSON.parse(readFileSync(new URL('../package.json', import.meta.url), 'utf8')).version); return 0; }
  const word = WORDS.has(rest[0]) ? rest.shift() : 'run';
  if (v.help || word === 'help') { print(HELP.trimEnd()); return 0; }
  const ctl = new AbortController();
  // The first time everything is put away. The second time it just ends, and the watchers put it away.
  const stop = () => { if (ctl.signal.aborted) process.exit(130); say(word === 'serve' ? '' : '\nStopping…'); ctl.abort(); };
  // A server simply ends. The watcher of its browser puts that away.
  if (word !== 'mcp') for (const s of ['SIGINT', 'SIGTERM']) process.on(s, stop);
  const text = rest.join(' ');
  const more = { on: follow(v.quiet), signal: ctl.signal };
  try {
    switch (word) {
      case 'scan': return await first(text, v, more);
      case 'init': await begin(text, v, more); if (!v.quiet) say('\nRead the tasks once and change what is not right. Then run: unsnag'); return 0;
      case 'run': return await everything(text, v, more);
      case 'check': return await look(text, v, more);
      case 'serve': return await show(text, v, more);
      case 'apply': return await put(rest[0], v);
      case 'build': return await make(v);
      case 'demo': return await demo(v, more);
      case 'setup': return await setup(rest, v);
      case 'mcp': await connect({ model: v.model, judge: v.judge, browser: v.browser }); return 0;
      default: return 2;
    }
  } catch (e) {
    if (ctl.signal.aborted) return 130;
    say(color(31, e.message));
    if (e instanceof Usage) say('See: unsnag --help');
    return 2;
  } finally { process.off('SIGINT', stop); process.off('SIGTERM', stop); }
}
