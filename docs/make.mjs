#!/usr/bin/env node
/**
 * Draws everything in docs/ that nobody types by hand: the pictures in docs/img, the numbers inside the
 * Markdown files, and docs/unsnag.pdf. Every number comes from docs/numbers.json.
 *
 *   node docs/make.mjs                                        everything
 *   node docs/make.mjs shop=unsnag-demo/.unsnag/result.json   takes over the numbers of a new run first
 *
 * `shop`, `nullboard` and `miniwob` can be given like this. The last one is the result.json of bench/miniwob.mjs in version 1.
 * Chrome or Chromium has to be installed, for social.png and the PDF. CHROME_PATH says where, if it is not found.
 */
import { execFile } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, dirname, join } from 'node:path';
import { promisify } from 'node:util';
import { book } from './book.mjs';
import * as draw from './pictures.mjs';

const here = (name) => new URL(name, import.meta.url);
const read = (name) => readFileSync(here(name), 'utf8');
const N = JSON.parse(read('numbers.json'));
/** What is written in the Rust files, such as the version. */
const rust = (name, re) => { const m = re.exec(read(`../${name}`)); if (!m) throw new Error(`${name} has no ${re}`); return m[1]; };
const say = (name, size = statSync(here(name)).size) => console.log(`docs/${name}  ${Math.round(size / 1024)} KB`);

// ------------------------------------------------------------------- numbers

/** What a run has measured, in the form of numbers.json. `file` is its result.json, `example` the name of one task to show. */
function measured(r, file, example) {
  const both = (x) => ({ tries: x.after.tries, before: x.before.ok, after: x.after.ok });
  const all = { ...both(r.all), stepsBefore: r.all.before.steps, stepsAfter: r.all.after.steps, chance: Number(r.all.chance.toPrecision(2)) };
  const spent = (calls, cost) => ({ calls, dollars: Math.round(cost * 100) / 100, minutes: Math.round(r.ms / 60000) });
  // A seed decides what a page of MiniWoB++ shows. So the fixer knew the pages, but not these versions of them.
  if (r.known) return { what: `a public benchmark, ${r.list.length} pages where visitors had trouble`, ...all, hold: { what: 'versions the fixing AI never saw', ...both(r.hold) }, tried: r.pages.tried, pages: r.list.length, fixes: r.fixes, ...spent(r.calls, r.cost) };
  const count = (list, test) => list.filter(test).length;
  const [first, then] = [r.before, r.after].map((list) => list.filter((v) => v.task === example));
  const usual = (list) => list.map((v) => v.steps).sort((a, b) => a - b)[list.length >> 1];
  return {
    tasks: r.tasks.length, ...all, ...(r.hold ? { hold: { tasks: count(r.tasks, (t) => t.hold), ...both(r.hold) } } : {}),
    fixes: r.fixes.length, kilobytes: Math.round(statSync(join(dirname(file), '../unsnag.js')).size / 102.4) / 10, elements: r.named.reduce((n, x) => n + x.hits, 0),
    pages: r.safe.pages, axeBefore: r.safe.axe.before, axeAfter: r.safe.axe.after, ...spent(r.spent.calls, r.spent.cost),
    rounds: r.rounds.map(({ ok, tries, steps }) => ({ ok, tries, steps })),
    ...(first.length ? { show: { task: example, tries: first.length, before: count(first, (v) => v.ok), after: count(then, (v) => v.ok), stepsBefore: usual(first), stepsAfter: usual(then) } } : {}),
    failed: count(r.before, (v) => !v.ok), unsure: count(r.before, (v) => !v.ok && v.done),
    pressed: { all: r.proofs.length, switches: count(r.proofs, (p) => p.again === 'back'), open: count(r.proofs, (p) => p.to), nothing: count(r.proofs, (p) => !p.to && !p.changed.length) },
  };
}

/** A number the way it stands in a text. */
function told(path) {
  if (path.endsWith('.oneIn')) { const n = 1 / told.raw(path.replace('.oneIn', '.chance')), round = 10 ** Math.max(0, Math.floor(Math.log10(n)) - 1); return (Math.round(n / round) * round).toLocaleString('en-US'); }
  const v = told.raw(path);
  return path.endsWith('.dollars') ? v.toFixed(2) : typeof v === 'number' ? v.toLocaleString('en-US') : v;
}
told.raw = (path) => { const v = path.split('.').reduce((o, key) => o?.[key], N); if (v === undefined) throw new Error(`docs/numbers.json has no "${path}"`); return v; };

const given = process.argv.slice(2).map((a) => /^(shop|nullboard|miniwob)=(.+)$/.exec(a) || [a]);
for (const [arg, name, file] of given) {
  if (!name) { console.error(`"${arg}" is not known. Give nothing, or shop=, nullboard= or miniwob= and a result.json`); process.exit(2); }
  const r = JSON.parse(readFileSync(file, 'utf8'));
  N[name] = { ...(name === 'miniwob' ? { name: 'MiniWoB++' } : {}), ...N[name], ...measured(r, file, N[name]?.show?.task) };
  if (!N.chart.includes(name)) N.chart.push(name);
  if (r.date.slice(0, 10) > N.date) N.date = r.date.slice(0, 10);
  if (name === 'shop') console.log('Not in a result.json: shop.draft. Type it in by hand from what the command printed in the first round');
}
if (given.length) writeFileSync(here('numbers.json'), `${JSON.stringify(N, null, 2)}\n`);

// ------------------------------------------------------------------- Markdown

const ROLES = [...rust('src/patch.rs', /const ROLES[^=]*= &?\[([^\]]+)\]/).matchAll(/"([^"]+)"/g)].map((m) => m[1]);
for (const name of ['README.md', 'CONTRIBUTING.md', 'SECURITY.md', ...['architecture', 'decisions', 'fixes', 'config', 'cli', 'api'].map((n) => `docs/${n}.md`)]) {
  const old = read(`../${name}`);
  const text = old.replace(/<!--= (.+?) -->.*?<!--\/-->/g, (_, words) => `<!--= ${words} -->${words.replace(/\{([\w.]+)\}/g, (_, path) => told(path))}<!--/-->`)
    .replace(/(<!-- roles -->\n).*(\n<!-- \/roles -->)/, (_, a, b) => `${a}${ROLES.map((r) => `\`${r}\``).join(', ')}${b}`);
  if (text !== old) { writeFileSync(here(`../${name}`), text); console.log(`${name}  new numbers`); }
}

// ------------------------------------------------------------------- pictures and PDF

const CHROMES = [
  process.env.CHROME_PATH, '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium',
  ...(process.env.PATH || '').split(delimiter).flatMap((dir) => ['google-chrome', 'google-chrome-stable', 'chromium', 'chromium-browser'].map((name) => join(dir, name))),
];

/** Lets the Chrome of this computer turn a page into a picture or a PDF, without a window. */
async function chrome(html, type) {
  const exe = CHROMES.find((path) => path && existsSync(path));
  if (!exe) throw new Error('No Chrome or Chromium found. It is needed for social.png and unsnag.pdf. CHROME_PATH can say where it is.');
  const dir = mkdtempSync(join(tmpdir(), 'unsnag-docs-')), out = join(dir, `out.${type}`);
  const args = type === 'png' ? ['--window-size=1280,640', `--screenshot=${out}`] : ['--no-pdf-header-footer', '--generate-pdf-document-outline', `--print-to-pdf=${out}`];
  try {
    writeFileSync(join(dir, 'page.html'), html);
    const run = () => promisify(execFile)(exe, ['--headless=new', '--disable-gpu', '--hide-scrollbars', '--no-first-run', '--force-prefers-reduced-motion', `--user-data-dir=${join(dir, 'chrome')}`, ...args, `file://${join(dir, 'page.html')}`], { timeout: 90_000 });
    // Now and then Chrome has written the file and then stumbles while it closes. So the file counts, and there is a second try.
    const whole = () => { try { return readFileSync(out).subarray(-32).includes(type === 'png' ? 'IEND' : '%%EOF'); } catch { return false; } };
    await run().catch((e) => whole() || run().catch(() => { if (!whole()) throw e; }));
    return readFileSync(out);
  } finally { rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }); }
}

mkdirSync(here('img/'), { recursive: true });
for (const name of ['banner', 'how', 'numbers', 'parts', 'loop', 'fix']) for (const mode of ['light', 'dark']) {
  writeFileSync(here(`img/${name}-${mode}.svg`), draw[name](draw.LOOK[mode], N));
  say(`img/${name}-${mode}.svg`);
}
const version = rust('Cargo.toml', /^version = "(.+)"$/m);
const [png, { pdf, pages }] = await Promise.all([
  chrome(`<!doctype html><meta charset="utf-8"><style>body{margin:0}svg{display:block}</style>${draw.social(draw.LOOK.dark)}`, 'png'),
  book({ version, date: N.date }, (html) => chrome(html, 'pdf')),
]);
writeFileSync(here('img/social.png'), png);
say('img/social.png');
writeFileSync(here('unsnag.pdf'), pdf);
console.log(`docs/unsnag.pdf  ${pages} pages, ${Math.round(pdf.length / 1024)} KB`);
