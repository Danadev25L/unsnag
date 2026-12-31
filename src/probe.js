/**
 * What does this button do? Nobody has to guess: every unclear control is pressed in a throw-away
 * copy of the site, and what changes is written down. A name that is based on that is a true name.
 */
import { Guard, Session } from 'pacenote';
import { enter, realm, sideBySide } from './app.js';
import { lines } from './inside.js';
import { States } from './states.js';
import { things, usable } from './view.js';

const cut = (s, n) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);

/**
 * What is different between two lists of lines, in words.
 * @param {string[]} a @param {string[]} b @param {number} [max] changes to tell @param {number} [whole] tell new blocks with up to so many lines of what is inside
 */
export function changes(a, b, max = 8, whole = 0) {
  let from = 0;
  let endA = a.length;
  let endB = b.length;
  while (from < endA && from < endB && a[from] === b[from]) from++;
  while (endA > from && endB > from && a[endA - 1] === b[endB - 1]) { endA--; endB--; }
  const x = a.slice(from, endA);
  const y = b.slice(from, endB);
  if (x.length * y.length > 4e6) return [`almost everything is new (${x.length} lines are now ${y.length})`];
  // The longest common part, the way "diff" does it.
  const w = y.length + 1;
  const t = new Uint32Array((x.length + 1) * w);
  for (let i = x.length - 1; i >= 0; i--) for (let j = y.length - 1; j >= 0; j--) t[i * w + j] = x[i] === y[j] ? t[(i + 1) * w + j + 1] + 1 : Math.max(t[(i + 1) * w + j], t[i * w + j + 1]);
  const out = [];
  const deep = (l) => l.length - l.trimStart().length;
  const tag = (l) => /^\s*<[\w-]+/.exec(l)[0];
  /** Of a whole block only the outermost element is told, with the texts inside it. */
  const blocks = (word, list) => {
    for (let k = 0; k < list.length;) {
      let end = k + 1;
      while (end < list.length && deep(list[end]) > deep(list[k])) end++;
      const texts = list.slice(k + 1, end).map((l) => l.slice(l.lastIndexOf('>') + 1)).filter(Boolean).join(' | ');
      if (whole && word === 'new' && end > k + 1) {
        const inner = list.slice(k, Math.min(end, k + whole)).map((l) => `  ${cut(l.slice(deep(list[k])), 160)}`);
        out.push(`new:\n${inner.join('\n')}${end - k > whole ? `\n  … ${end - k - whole} more lines` : ''}`);
      } else out.push(`${word}: ${list[k].trim()}${texts ? ` with "${cut(texts, 120)}" in it` : ''}`);
      k = end;
    }
  };
  /** Of three equal cards the second is gone: then the block should begin where the card begins, not in the middle of it. */
  const slide = (all, i, n) => { let best = i; for (let k = i; k > 0 && all[k - 1] === all[k + n - 1]; k--) if (deep(all[k - 1]) < deep(all[best])) best = k - 1; return all.slice(best, best + n); };
  const flush = (i, j, n, m) => {
    if (!n || !m) { if (n) blocks('gone', slide(x, i, n)); if (m) blocks('new', slide(y, j, m)); return; }
    const gone = x.slice(i, i + n);
    let fresh = y.slice(j, j + m);
    const left = [];
    for (const g of gone) { const k = fresh.findIndex((f) => tag(f) === tag(g)); if (k < 0) { left.push(g); continue; } blocks('gone', left.splice(0)); blocks('new', fresh.slice(0, k)); out.push(`${g.trim()} is now ${fresh[k].trim()}`); fresh = fresh.slice(k + 1); }
    blocks('gone', left);
    blocks('new', fresh);
  };
  for (let i = 0, j = 0, n = 0, m = 0; ;) {
    const [a1, b1] = [i + n, j + m];
    if (a1 >= x.length && b1 >= y.length) { flush(i, j, n, m); break; }
    if (a1 < x.length && b1 < y.length && x[a1] === y[b1]) { flush(i, j, n, m); [i, j, n, m] = [a1 + 1, b1 + 1, 0, 0]; } else if (b1 >= y.length || (a1 < x.length && t[(a1 + 1) * w + b1] >= t[a1 * w + b1 + 1])) n++; else m++;
  }
  return out.length > max ? [...out.slice(0, max), `and ${out.length - max} more changes`] : out;
}

/** The shortest way that a visitor took to every page they saw. */
export function ways(visits) {
  const best = new Map();
  for (const v of visits) for (const t of v.turns) {
    const acts = v.acts.slice(0, t.acts).filter((a) => a.ok && !/^(wait|scroll|read|note)$/.test(a.cmd.verb));
    if (t.state && !(best.get(t.state)?.acts.length <= acts.length)) best.set(t.state, { start: v.turns[0].url, acts });
  }
  return best;
}

const list = (snap) => usable(snap).map((n) => `${n.r} ${n.n}`).join('\n');
const wanted = (state) => state.controls.map((n) => `${n.r} ${n.n}`).join('\n');

/** Brings a fresh copy into the same state again. Nothing if that does not work. */
async function reach(page, site, state, way, guard) {
  const from = async (path) => { await page.goto(new URL(path, site).href); const s = new Session(page, { guard }); await s.see(); return s; };
  const s = await from(state.path);
  if (list(s.snap) === wanted(state)) return s;
  const u = new URL(way.start);
  const r = await from(u.pathname + u.search + u.hash);
  for (const a of way.acts) {
    const i = a.print?.css ? await page.call('locate', a.print.css) : 0;
    if (a.cmd.i !== undefined && !i) return null;
    await r.act(i ? { ...a.cmd, i } : a.cmd);
  }
  return list(r.snap) === wanted(state) ? r : null;
}

/**
 * @typedef {object} Proof
 * @property {string} key everything that looks like it on this kind of page has the same key
 * @property {string} page kind of page, such as /product/*
 * @property {string} path the page it was tried on, such as /product/7
 * @property {string} css
 * @property {string} html
 * @property {string} to where it leads, if it leads to another page
 * @property {string[]} sent what the page asked the server for
 * @property {string[]} changed
 * @property {'back' | 'more' | 'nothing' | 'gone' | ''} again what pressing it a second time does
 * @property {string} over it only shows up while the mouse is over this
 * @property {string} state the page right after pressing it, kept like the pages of the visitors
 */

/** Presses one control in one copy. @returns {Promise<Proof | null>} */
async function press(browser, app, site, states, { key, state, way, control }) {
  const page = await browser.newPage({ plain: true });
  const guard = new Guard({ allow: 'all', only: realm(site, app.config.hosts) });
  try {
    await enter(page, site, app.config.enter);
    const s = await reach(page, site, state, way, guard);
    const i = s && await page.call('locate', control.css);
    if (!i) return null;
    const url = (await page.where()).url;
    const before = await page.eval(lines);
    const asked = new Set(page.requests.map((q) => q.id));
    // A plain reading does not show it. So it is added by hand, together with what the mouse has to be over.
    if (control.by) s.snap.nodes.push({ k: 'control', p: -1, i, r: control.role, n: control.name, hov: await page.call('locate', control.by) });
    const r = await s.act({ verb: 'click', i });
    const now = await page.where();
    const sent = page.requests.filter((q) => !asked.has(q.id)).map((q) => `${q.method} ${cut(q.url.replace(site, ''), 80)}`);
    const proof = { key, page: state.kind, path: state.path, css: control.css, html: control.html, to: '', sent: [...new Set(sent)].slice(0, 4), changed: [], again: '', over: control.over, state: '' };
    // Nobody has to go to another website to know that it leads there.
    const led = new URL((r.blocked && r.node?.u) || r.where.url, url);
    if (guard.address(led.href)) return { ...proof, sent: [], to: `another website${/^http/.test(led.protocol) ? `, ${led.host}${cut(led.pathname, 60)}` : ''}` };
    if (!r.ok) return null;
    const [was, is] = [new URL(url), new URL(now.url)];
    if (was.origin !== is.origin || was.pathname !== is.pathname) return { ...proof, to: `${is.origin === was.origin ? '' : is.host}${is.pathname}${is.search}${now.title ? ` "${now.title}"` : ''}` };
    const after = await page.eval(lines);
    proof.changed = changes(before, after);
    if (is.href !== was.href) proof.changed.unshift(`the address is now ${is.pathname}${is.search}${is.hash}`);
    if (after.join('\n') === before.join('\n')) return proof;
    proof.state = await states.take(page, s.snap, true);
    const j = await page.call('locate', control.css);
    if (!j) return { ...proof, again: 'gone' };
    if ((await s.act({ verb: 'click', i: j }))?.ok === false || new URL((await page.where()).url).pathname !== is.pathname) return proof;
    const then = (await page.eval(lines)).join('\n');
    return { ...proof, again: then === before.join('\n') ? 'back' : then === after.join('\n') ? 'nothing' : 'more' };
  } catch { return null; } finally { await page.close(); }
}

/**
 * Finds what is unclear on all pages the visitors saw and tries it out.
 * @param {{browser: import('pacenote').Browser, app: import('./app.js').App, states: States, visits: object[], known?: Proof[], live?: boolean, parallel?: number, max?: number, twice?: number}} o `known`: was tried before and does not have to be tried again. `live`: it is a website in real use, so nothing is pressed
 * @returns {Promise<Proof[]>}
 */
export async function probe({ browser, app, states, visits, known: old = [], live = false, parallel = 6, max = 60, twice = 2 }) {
  // An unclear control has no name that could warn anybody. It may be the one that deletes the account.
  if (live) return [];
  const known = ways(visits);
  // After a long way it is only seldom possible to get to the same place again.
  const all = [...states.all.values()].filter((s) => known.get(s.id)?.acts.length <= 6).sort((a, b) => known.get(a.id).acts.length - known.get(b.id).acts.length);
  const found = await States.open(browser, all, things, { plain: false });
  const count = new Map();
  for (const p of old) count.set(p.key, (count.get(p.key) || 0) + 1);
  const jobs = [];
  /** The same link at the top of every page is only tried once, and nothing is tried again that was tried before. */
  const same = new Set(old.map((p) => `${p.css} ${p.html}`));
  all.forEach((state, k) => {
    for (const control of found[k]) {
      if (control.clear) continue;
      // Two of a kind show what is the same for all of them and what is not.
      const key = `${state.kind} ${control.kind}`;
      const n = count.get(key) || 0;
      const id = `${control.css} ${control.html}`;
      if (n >= twice || same.has(id) || (n && jobs.some((j) => j.key === key && j.control.css === control.css))) continue;
      same.add(id);
      count.set(key, n + 1);
      jobs.push({ key, state, way: known.get(state.id), control });
    }
  });
  const tried = await sideBySide(jobs.filter((j) => !/^(textbox|searchbox|password|combobox|listbox|spinbutton|slider|date|time|file|color)$/.test(j.control.role)).slice(0, max).map((j) => () => app.use((site) => press(browser, app, site, states, j))), parallel);
  return tried.filter(Boolean);
}

/** The proofs as lines for the AI that writes the names. */
export const proofText = (p) => `${p.html}\n  at ${p.css}${p.over ? `\n  it only shows up while the mouse is over: ${cut(p.over, 80)}` : ''}${p.to ? `\n  pressing it opens ${p.to}` : ''}${p.sent.length && !p.to ? `\n  pressing it sends ${p.sent.join(', ')}` : ''}${p.to ? '' : p.changed.length ? `\n  after that:\n${p.changed.map((c) => `    ${cut(c, 330)}`).join('\n')}` : '\n  after that nothing is different'}${{ back: '\n  pressing it again takes it all back: it is a switch', nothing: '\n  pressing it again changes nothing more', gone: '\n  after that it is gone', more: '\n  pressing it again changes more', '': '' }[p.again]}`;
