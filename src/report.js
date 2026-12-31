/**
 * What came out, for people and for coding agents: a page to read, replays, a list of fixes
 * to build into the source, and the files for the website.
 *
 * On the page every try is a thread. Its length is the number of steps, a loop is a place
 * where the visitor got stuck, a knot at the end means that the task was done.
 *
 * Names and texts come from the website, so they are never put into the page as HTML.
 */
import { mkdir, writeFile } from 'node:fs/promises';
import { basename, dirname, join, relative } from 'node:path';
import { report as replay } from 'pacenote';
import { build, tidy } from './patch.js';
import { SNAGS, snagsOf } from './snags.js';

const safe = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const cut = (s, n) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);
const few = (n, one, many = `${one}s`) => `${n.toLocaleString('en-US')} ${n === 1 ? one : many}`;
const money = (c) => `$${c < 0.1 ? c.toFixed(3) : c.toFixed(2)}`;
const time = (ms) => (ms < 90000 ? `${Math.round(ms / 1000)} seconds` : `${Math.round(ms / 60000)} minutes`);
const percent = (from, to) => (from ? Math.round((1 - to / from) * 100) : 0);

/** How likely it is that luck did it, said the way people say it. @param {number} p */
export function odds(p) {
  if (p >= 0.05) return `This can still be luck: without any effect, a result this good comes up ${p > 0.95 ? 'almost always' : `${Math.round(p * 100)} times in 100`}. More tries would tell.`;
  const n = 1 / p;
  const round = 10 ** Math.max(0, Math.floor(Math.log10(n)) - 1);
  return n > 1e9 ? 'It is practically impossible that this is luck.' : `Luck alone gives a result this good about once in ${(Math.round(n / round) * round).toLocaleString('en-US')} times.`;
}

/** The names a fix gives, as people would say them. */
const called = (set) => set['aria-label'] || set.alt || set['aria-valuetext'] || '';
const states = (set) => Object.entries(set).filter(([a]) => !/^(role|aria-label|alt)$/.test(a)).map(([a, v]) => `${a}="${v}"`);

// ------------------------------------------------------------------ the page

const STYLE = `
:root { color-scheme: light dark; --cloth: #c8d5e7; --patch: #dae4f1; --seam: #9db1cd; --ink: #14203a; --soft: #3f5170; --before: #2c4d8c; --after: #a34400; --bad: #a01c2c; }
@media (prefers-color-scheme: dark) { :root { --cloth: #16213a; --patch: #1f2d4d; --seam: #3a4c74; --ink: #e6ecf7; --soft: #a9b8d4; --before: #a9bde4; --after: #f4a53f; --bad: #ff9d94; } }
* { box-sizing: border-box; }
body { margin: 0; background: var(--cloth); color: var(--ink); font: 16px/1.5 Seravek, "Gill Sans Nova", Ubuntu, Calibri, "Noto Sans", "DejaVu Sans", sans-serif; }
header, section { max-width: 1240px; margin: 0 auto; padding: 0 clamp(16px, 4vw, 48px); }
header { padding-top: 40px; }
h1 { font-size: clamp(30px, 4.6vw, 54px); line-height: 1.06; letter-spacing: -.01em; margin: 0 0 14px; max-width: 24ch; text-wrap: balance; }
h2 { font-size: 26px; line-height: 1.2; margin: 60px 0 6px; }
h3 { font-size: 17px; margin: 26px 0 6px; overflow-wrap: anywhere; }
p { margin: 0 0 12px; max-width: 72ch; }
.lead { font-size: 19px; }
.soft, .key { color: var(--soft); }
.now { color: var(--after); }
.key { display: flex; flex-wrap: wrap; gap: 4px 22px; align-items: center; margin: 18px 0 0; padding: 0; list-style: none; font-size: 14px; }
.key svg { width: 46px; height: 24px; vertical-align: middle; margin-right: 6px; }
table { border-collapse: collapse; width: 100%; }
th, td { text-align: left; vertical-align: top; padding: 10px 18px 10px 0; border-top: 2px dashed var(--seam); }
th { font-weight: 600; }
thead th { border: 0; padding-bottom: 4px; font-size: 14px; color: var(--soft); }
td:last-child, th:last-child { padding-right: 0; }
td { overflow-wrap: anywhere; }
.goal { display: block; font-weight: 400; color: var(--soft); font-size: 14px; }
.tries th:first-child { width: 28%; }
.tries td { width: 36%; padding-right: 18px; }
.tries svg { display: block; width: 100%; height: auto; overflow: visible; }
.tries .score { display: block; font-size: 14px; color: var(--soft); }
.thread { fill: none; stroke-width: 2.6; stroke-linecap: round; stroke-linejoin: round; }
.b .thread, .b .knot { stroke: var(--before); } .a .thread, .a .knot { stroke: var(--after); }
.b .knot { fill: var(--before); } .a .knot { fill: var(--after); }
.knot { stroke-width: 2; } .knot.hollow { fill: var(--cloth); }
.frayed { fill: none; stroke: var(--bad); stroke-width: 2; stroke-linecap: round; }
.stuck td:first-child { white-space: nowrap; } .stuck td:nth-child(2) { width: 40%; }
.fixes td:first-child { width: 34%; } .fixes td:last-child { width: 13%; white-space: nowrap; }
code { font: 13px/1.5 ui-monospace, "SF Mono", Consolas, monospace; overflow-wrap: anywhere; }
pre { margin: 6px 0 14px; padding: 12px 14px; background: var(--patch); border-radius: 4px; overflow-x: auto; }
ul { margin: 0 0 12px; padding-left: 20px; } li { margin: 0 0 6px; max-width: 80ch; }
a { color: inherit; text-underline-offset: 3px; } a:focus-visible { outline: 3px solid var(--after); outline-offset: 2px; }
.scroll { overflow-x: auto; }
footer { height: 72px; }
@media (max-width: 760px) { .tries, .tries tbody, .tries tr, .tries th, .tries td { display: block; width: auto !important; } .tries thead { display: none; } .tries th, .tries td { padding-right: 0; } .tries td { border: 0; padding-top: 0; } .tries .score::before { content: attr(data-when) ": "; } .fixes td:last-child { white-space: normal; } .stuck, .stuck tbody, .stuck tr, .stuck td { display: block; width: auto !important; } .stuck thead { display: none; } .stuck td { border: 0; padding: 0 0 4px; } .stuck td:first-child { border-top: 2px dashed var(--seam); padding-top: 10px; white-space: normal; } .stuck td:last-child { padding-bottom: 12px; } .stuck td:last-child::before { content: "Tries: "; } }
@media print { body { background: none; } }
`;

/** One try as a thread, drawn into a strip that is `wide` for `most` steps. */
function thread(v, y, wide, most) {
  const unit = (wide - 24) / most;
  const stuck = new Set(snagsOf(v).filter((s) => s.turn < v.turns.length - 1 || v.ok).map((s) => s.turn));
  const n = (x) => Number(x.toFixed(1));
  let x = 6;
  let d = `M${n(x)} ${y}`;
  for (let i = 0; i < Math.max(1, v.steps); i++) {
    const to = x + unit;
    if (stuck.has(i)) { const r = Math.min(8, unit * 0.62); d += `C${n(to + r)} ${y},${n(to + r * 0.6)} ${y - 15},${n(x + unit / 2)} ${y - 15}S${n(x - r)} ${y},${n(to)} ${y}`; } else d += `Q${n(x + unit / 2)} ${n(y + (i % 2 ? 1.6 : -1.6))},${n(to)} ${y}`;
    x = to;
  }
  const say = `${v.ok ? 'done' : v.done ? 'it had worked, but the visitor could not tell' : 'not done'}, ${few(v.steps, 'step')}${stuck.size ? `, stuck ${few(stuck.size, 'time')}` : ''}${v.ok ? '' : `. ${cut(v.why || '', 160)}`}`;
  const end = v.ok || v.done ? `<circle class="knot${v.ok ? '' : ' hollow'}" cx="${n(x + 4)}" cy="${y}" r="4.4"/>` : `<path class="frayed" d="M${n(x)} ${y}l9 -6M${n(x)} ${y}l11 .5M${n(x)} ${y}l8 6.5"/>`;
  return { say, svg: `<g><title>${safe(say)}</title><path class="thread" d="${d}"/>${end}<rect x="0" y="${y - 17}" width="${wide}" height="24" fill="none" pointer-events="all"/></g>` };
}

/** All tries of one task, one below the other. */
function strip(list, most, name) {
  if (!list.length) return '';
  const wide = 430;
  const all = list.map((v, i) => thread(v, 20 + i * 24, wide, most));
  return `<svg class="${name}" viewBox="0 0 ${wide} ${list.length * 24 + 6}" role="img" aria-label="${safe(all.map((t, i) => `Try ${i + 1}: ${t.say}`).join('. '))}">${all.map((t) => t.svg).join('')}</svg>`;
}

const score = (list, when) => `<span class="score" data-when="${when}">${list.filter((v) => v.ok).length} of ${list.length} done, ${(list.reduce((n, v) => n + v.steps, 0) / (list.length || 1)).toFixed(1).replace('.0', '')} steps on average</span>`;

/** The threads of some tasks, before and with the fixes. */
function threads(tasks, before, after, most) {
  const row = (t) => {
    const [b, a] = [before, after].map((l) => l.filter((v) => v.task === t.name));
    return `<tr><th scope="row">${safe(t.name)}${t.goal === t.name ? '' : `<span class="goal">${safe(t.goal)}</span>`}</th><td>${strip(b, most, 'b')}${score(b, 'Before')}</td><td>${strip(a, most, 'a')}${score(a, 'With the fixes')}</td></tr>`;
  };
  return `<table class="tries"><thead><tr><th scope="col">Task</th><th scope="col">Before</th><th scope="col">With the fixes</th></tr></thead><tbody>${tasks.map(row).join('')}</tbody></table>`;
}

const KEY = `<ul class="key"><li><svg class="b" viewBox="0 0 46 24" aria-hidden="true"><path class="thread" d="M4 17Q15 14,26 17T42 17"/></svg>each thread is one try, its length is the number of steps</li><li><svg class="b" viewBox="0 0 46 24" aria-hidden="true"><path class="thread" d="M4 19H16C38 19,34 4,24 4S8 19,30 19H42"/></svg>stuck</li><li><svg class="b" viewBox="0 0 46 24" aria-hidden="true"><path class="thread" d="M4 14H32"/><circle class="knot" cx="36" cy="14" r="4.4"/></svg>done</li><li><svg class="b" viewBox="0 0 46 24" aria-hidden="true"><path class="thread" d="M4 14H32"/><circle class="knot hollow" cx="36" cy="14" r="4.4"/></svg>done, but the visitor could not tell</li><li><svg class="b" viewBox="0 0 46 24" aria-hidden="true"><path class="thread" d="M4 14H30"/><path class="frayed" d="M30 14l9 -6M30 14l11 .5M30 14l8 6.5"/></svg>not done</li></ul>`;

/** Where visitors got stuck before, in one line each. */
const trouble = (p) => Object.entries(p.what).sort((a, b) => b[1] - a[1]).map(([w, n]) => `${SNAGS[w]}${n > 1 ? ` (${n} times)` : ''}`).join(', ');

/** @param {import('./loop.js').Result} r @param {{files?: Record<string, string>}} [o] names of the other files, for the links */
export function html(r, { files = {} } = {}) {
  const { all, hold } = r;
  const good = r.fixes.length > 0;
  const title = !good ? `AI agents finished ${all.before.ok} of ${all.before.tries} tries. There was nothing to fix.` : `AI agents now finish ${all.after.ok} of ${all.after.tries} tries. Before the fixes it was ${all.before.ok}.`;
  const [open, held] = [r.tasks.filter((t) => !t.hold), r.tasks.filter((t) => t.hold)];
  const most = Math.max(4, ...[...r.before, ...r.after].map((v) => v.steps));
  const byPage = Map.groupBy(r.fixes.map((f, i) => ({ f, i })), ({ f }) => f.page || 'every page');
  const shown = r.places.filter((p) => p.css && p.visits > 0).slice(0, 12);
  const fix = ({ f, i }) => {
    const n = r.named?.[i];
    const names = [...new Set((n?.examples || []).map((e) => called(e.set)).filter(Boolean))].slice(0, 3);
    if (!names.length && called(f.set)) names.push(called(f.set));
    return `<tr><td>${names.length ? names.map((x) => `“${safe(cut(x, 90))}”`).join(', ') : safe([f.set.role, ...states(f.set)].filter(Boolean).join(', '))}${names.length && (f.set.role || states(f.set).length) ? `<span class="goal">${safe([f.set.role, ...states(f.set)].filter(Boolean).join(', '))}</span>` : ''}</td><td>${safe(f.why || '')}<br><code>${safe(f.find)}</code></td><td>${n && n.used !== null ? few(n.used, 'try', 'tries') : ''}</td></tr>`;
  };
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<title>${safe(title)}</title>
<style>${STYLE}</style>
</head>
<body>
<header>
<h1>${safe(title)}</h1>
${good ? `<p class="lead">${all.after.steps < all.before.steps ? `They also need ${percent(all.before.steps, all.after.steps)} % fewer steps (${all.before.steps} before, ${all.after.steps} now). ` : ''}${safe(odds(all.chance))}</p>` : ''}
${hold && good ? `<p class="lead">On the ${few(held.length, 'task')} that the AI writing the fixes never heard of, it went from ${hold.before.ok} to ${hold.after.ok} of ${hold.after.tries}.</p>` : ''}
<p class="soft">${safe(r.date.slice(0, 10))}. Visitors: ${safe(r.models.visitor)}. Fixes by ${safe(r.models.fixer)}. ${few(r.spent.calls, 'AI call')}, ${money(r.spent.cost)}, ${time(r.ms)}.${files.replays ? ` <a href="${safe(files.replays)}">Watch the tries step by step</a>` : ''}</p>
${KEY}
</header>
<section aria-label="All tries">
${threads(open, r.before, r.after, most)}
${held.length ? `<h2>Tasks the fixer never heard of</h2><p>These were kept back. They show whether the website has really become clearer, or whether the fixes only fit the tasks above.</p>${threads(held, r.before, r.after, most)}` : ''}
</section>
${shown.length ? `<section><h2>Where visitors got stuck before</h2><div class="scroll"><table class="stuck"><thead><tr><th scope="col">Page</th><th scope="col">What they used</th><th scope="col">What happened</th><th scope="col">Tries</th></tr></thead><tbody>${shown.map((p) => `<tr><td><code>${safe(p.page)}</code></td><td>${p.name ? `“${safe(cut(p.name, 60))}”` : `something without a name${p.hint ? ` (${safe(cut(p.hint, 40))})` : ''}`}<br><code>${safe(cut(p.css, 90))}</code></td><td>${safe(trouble(p))}</td><td>${p.visits}</td></tr>`).join('')}</tbody></table></div></section>` : ''}
${good ? `<section><h2>${few(r.fixes.length, 'fix', 'fixes')}</h2><p>Each one adds a hidden name, a role or a state. On the right is how many of the ${all.after.tries} last tries used it.</p>
${[...byPage].sort((a, b) => (a[0] === 'every page' ? -1 : b[0] === 'every page' ? 1 : a[0].localeCompare(b[0]))).map(([page, list]) => `<h3>${page === 'every page' ? 'On every page' : `On <code>${safe(page)}</code>`}</h3><table class="fixes"><tbody>${list.map(fix).join('')}</tbody></table>`).join('')}
</section>` : ''}
<section><h2>Did anything else change?</h2>
<ul>
<li>${!good ? 'Nothing was changed.' : `People see no difference. ${few(r.safe.pages, 'page')} ${r.safe.pages === 1 ? 'was' : 'were'} compared with and without the fixes: the same styles and boxes${r.safe.pictures ? ', and the same picture in Chrome, dot by dot' : ''}.`}</li>
<li>Accessibility errors on these pages (axe-core): ${r.safe.axe.before} before, <span class="now">${r.safe.axe.after} with the fixes</span>.</li>
${r.dropped.length ? `<li>${few(r.dropped.length, 'idea was', 'ideas were')} thrown away, because they were not true, did nothing or could be noticed.</li>` : ''}
</ul>
${r.also.length ? `<h3>Other AIs</h3><table><thead><tr><th scope="col">Visitor</th><th scope="col">Before</th><th scope="col">With the fixes</th><th scope="col">Steps</th></tr></thead><tbody>${r.also.map((m) => `<tr><th scope="row">${safe(m.model)}</th><td>${m.all.before.ok} of ${m.all.before.tries}</td><td>${m.all.after.ok} of ${m.all.after.tries}</td><td>${m.all.before.steps} → ${m.all.after.steps}</td></tr>`).join('')}</tbody></table>` : ''}
</section>
${good ? `<section><h2>What to do now</h2>
<p>Put this line first into the head of every page. It is one small file, and <code>unsnag.off()</code> in the browser console takes everything away again.</p>
<pre><code>&lt;script src="/${safe(files.script || 'unsnag.js')}"&gt;&lt;/script&gt;</code></pre>
<p>Or build the fixes into your source, which is even better.${files.list ? ` <a href="${safe(files.list)}">${safe(basename(files.list))}</a> lists them for you or your coding agent.` : ''} After that the file is not needed any more.</p>
<p>To find out when something breaks again, run <code>unsnag check</code> with your tests.</p></section>` : ''}
<footer></footer>
</body>
</html>
`;
}

// ------------------------------------------------------------- for coding agents

/** The fixes as a to-do list for the source code. @param {import('./loop.js').Result} r */
export function markdown(r) {
  const tick = (s) => { const n = Math.max(0, ...[...String(s).matchAll(/`+/g)].map((m) => m[0].length)) + 1; return `${'`'.repeat(n)}${n > 1 ? ' ' : ''}${s}${n > 1 ? ' ' : ''}${'`'.repeat(n)}`; };
  const byPage = Map.groupBy(r.fixes.map((f, i) => ({ f, i })), ({ f }) => f.page || '');
  const one = ({ f, i }) => {
    const n = r.named?.[i];
    const lines = [`- [ ] ${f.why || 'This says too little.'}`, `  - Element: ${tick(f.find)}`];
    const e = n?.examples?.[0];
    if (e) lines.push(`  - Now: ${tick(e.html)}`);
    lines.push(`  - Give it: ${Object.entries(tidy(f).set).map(([a, v]) => tick(`${a}="${v}"`)).join(' ')}`);
    if (/\{/.test(Object.values(f.set).join(''))) lines.push(`  - For example: ${(n?.examples || []).map((x) => tick(Object.entries(x.set).map(([a, v]) => `${a}="${v}"`).join(' '))).join(' or ') || 'depends on the page'}`);
    return lines.join('\n');
  };
  return `# Build these fixes into the source

AI agents and screen readers cannot tell what some parts of this website are. Unsnag found them by watching ${few(r.all.before.tries, 'try', 'tries')} of ${r.models.visitor}, ${r.all.before.ok} of which worked. With the fixes below ${r.all.after.ok} of ${r.all.after.tries} worked.

For each point, find the element in the source and add what is missing there. Prefer real HTML over ARIA: a \`<button>\` instead of a \`<div role="button">\`, a \`<label>\` instead of an \`aria-label\`, an \`alt\` for a picture. Do not change what people see.

Parts in braces have to be filled in by your code: \`{text:h3}\` is the text of the \`h3\` inside the closest box that has one, \`{is:.on}\` is \`true\` if the element matches \`.on\` and \`false\` if not, \`{value:input}\` is what is in that field, \`{attr:data-id}\` is an attribute. States must change together with the page.

When all of them are done, remove \`unsnag.js\` from the website and run \`unsnag check --bare\`. It has to do as well as before.

${[...byPage].map(([page, list]) => `## ${page ? `On ${tick(page)}` : 'On every page'}\n\n${list.map(one).join('\n')}`).join('\n\n')}
`;
}

// ---------------------------------------------------------- for the page of a run

/** Only the numbers, for scripts. @param {import('./loop.js').Result} r */
export const briefly = (r) => {
  const sides = (c) => c && { before: { ok: c.before.ok, tries: c.before.tries, steps: c.before.steps }, after: { ok: c.after.ok, tries: c.after.tries, steps: c.after.steps }, chance: c.chance };
  return { fixes: r.fixes.length, ...sides(r.all), hold: sides(r.hold), also: r.also.map((m) => ({ model: m.model, ...sides(m.all) })), models: r.models, axe: r.safe.axe, spent: r.spent, ms: r.ms };
};

/** Text that stays as it is, in Markdown. */
export const block = (text) => `<pre>${safe(text)}</pre>`;

/** The result as Markdown, short enough for the summary of a run on GitHub. @param {import('./loop.js').Result | import('./loop.js').Check} r */
export function state(r) {
  // What a website writes must not become part of the page.
  const plain = (s) => safe(cut(String(s).replace(/\s+/g, ' '), 160)).replace(/[|\\`*_[\]~]/g, '\\$&');
  if (!('before' in r)) {
    const good = r.tasks.filter((t) => t.ok).length;
    return `### Unsnag: ${good} of ${few(r.tasks.length, 'task works', 'tasks work')}\n\n| | Task | Steps | |\n|---|---|---|---|\n${r.tasks.map((t) => `| ${t.ok ? '✅' : t.lost ? '❌' : '➖'} | ${plain(t.task)} | ${t.ok ? t.steps : ''} | ${t.ok ? (t.tries.length > 1 ? `at try ${t.tries.length}` : '') : `${plain(t.why)}${t.was ? ` (${t.was} when the fixes were made)` : ''}`} |`).join('\n')}\n${r.stale.length ? `\n${few(r.stale.length, 'fix finds', 'fixes find')} nothing any more, and something new has no name there: ${r.stale.map((s) => `${plain(s.fix.find)} on ${plain(s.page)}`).join(', ')}\n` : ''}\nVisitor: ${plain(r.model)}`;
  }
  const row = (name, c) => `| ${name} | ${c.before.ok} of ${c.before.tries} | ${c.after.ok} of ${c.after.tries} | ${c.before.steps} → ${c.after.steps} |`;
  if (!r.fixes.length) return `### Unsnag: ${r.all.before.ok} of ${few(r.all.before.tries, 'try', 'tries')} worked, no fixes`;
  return `### Unsnag: ${r.all.before.ok} → ${r.all.after.ok} of ${few(r.all.after.tries, 'try', 'tries')} work\n\n| | Before | With the fixes | Steps |\n|---|---|---|---|\n${[row('All tasks', r.all), ...(r.hold ? [row('Tasks the fixer never saw', r.hold)] : []), ...r.also.map((m) => row(`All tasks, ${plain(m.model)}`, m.all))].join('\n')}\n\n${few(r.fixes.length, 'fix', 'fixes')}. ${r.all.after.ok > r.all.before.ok ? `${odds(r.all.chance)} ` : ''}Accessibility errors: ${r.safe.axe.before} → ${r.safe.axe.after}. ${money(r.spent.cost)}, ${time(r.ms)}.`;
}

// ------------------------------------------------------------------------ files

/** Of every task one try before, a failed one if there is one, and one with the fixes. */
export function replays(r, max = 12e6) {
  const picked = [];
  let size = 0;
  for (const t of r.tasks) {
    const b = r.before.filter((v) => v.task === t.name);
    const list = [['before', b.find((v) => !v.ok) || [...b].sort((x, y) => y.steps - x.steps)[0]], ...(r.after === r.before ? [] : [['with the fixes', r.after.find((v) => v.task === t.name && v.ok) || r.after.find((v) => v.task === t.name)]])];
    for (const [when, v] of list) {
      const trace = v?.trace && { ...v.trace, label: `${t.name}, ${when}` };
      const more = trace ? JSON.stringify(trace).length : 0;
      if (trace && size + more < max) { picked.push(trace); size += more; }
    }
  }
  return picked;
}

/** The patch file, with the proof that it works. `lost`: tasks that once worked with other fixes, and how well. `left`: how many kinds of things still have no name, page by page. */
export const patchOf = (r) => ({
  unsnag: 1, made: r.date, ...(r.site ? { site: r.site } : {}),
  proof: { model: r.models.visitor, tries: r.all.after.tries, before: r.all.before.ok, after: r.all.after.ok, stepsBefore: r.all.before.steps, stepsAfter: r.all.after.steps, chance: Number(r.all.chance.toPrecision(2)), tasks: Object.fromEntries(r.all.tasks.map((t) => [t.task, [t.before, t.after].map((l) => `${l.filter(Boolean).length}/${l.length}`)])), ...(Object.keys(r.lost || {}).length ? { lost: r.lost } : {}), ...(Object.keys(r.left || {}).length ? { left: r.left } : {}) },
  fixes: r.fixes.map(tidy),
});

/**
 * Writes everything: the patch and unsnag.js next to unsnag.json, the rest into the folder for results.
 * @param {import('./loop.js').Result} r @param {{patch: string, out: string}} config
 * @returns {Promise<{patch: string, script: string, report: string, replays: string, list: string, result: string}>} the files
 */
export async function save(r, config) {
  const files = { patch: config.patch, script: join(dirname(config.patch), 'unsnag.js'), report: join(config.out, 'report.html'), replays: join(config.out, 'replays.html'), list: join(config.out, 'FIXES.md'), result: join(config.out, 'result.json') };
  await mkdir(config.out, { recursive: true });
  const patch = patchOf(r);
  const runs = replays(r);
  const slim = (v) => { const { trace, acts, turns, broken, ...rest } = v; return { ...rest, stuck: snagsOf(v).map(({ what, page, css, name, say }) => ({ what, page, css, name, say })) }; };
  const result = { ...r, before: r.before.map(slim), after: r.after.map(slim), also: r.also.map((m) => ({ ...m, before: m.before.map(slim), after: m.after.map(slim) })) };
  await Promise.all([
    writeFile(files.report, html(r, { files: { ...(runs.length ? { replays: basename(files.replays) } : {}), list: basename(files.list), script: basename(files.script) } })),
    ...(runs.length ? [writeFile(files.replays, replay(runs, { title: 'All tries' }))] : []),
    writeFile(files.list, markdown(r)),
    // Results are for looking at and do not belong into the repository.
    writeFile(join(config.out, '.gitignore'), '*\n', { flag: 'wx' }).catch(() => {}),
    writeFile(files.result, `${JSON.stringify(result, null, 1)}\n`),
    ...(r.fixes.length ? [writeFile(files.patch, `${JSON.stringify(patch, null, 2)}\n`), writeFile(files.script, build(patch))] : []),
  ]);
  return files;
}

/** A path as one would type it. */
export const near = (file) => { const p = relative(process.cwd(), file); return p.startsWith('..') ? file : p; };
