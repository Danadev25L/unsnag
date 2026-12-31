/**
 * Where visitors got stuck. This is found without any AI, only from what they did and what came of it.
 */
import { kindOf } from './patch.js';

/** What can go wrong, in words for people. */
export const SNAGS = {
  blind: 'pressed it and could see no change',
  missed: 'wanted to use something and could not',
  again: 'pressed the same thing again and again',
  circles: 'came back to the same page again and again',
  lost: 'gave up',
  late: 'ran out of steps',
  believed: 'thought it was done, but it was not',
  unsure: 'had done it, but could not tell',
};

/** What was done between two looks at the page. */
const actsOf = (v, i) => v.acts.slice(v.turns[i].acts, v.turns[i + 1]?.acts ?? v.acts.length);
const path = (url) => { const u = new URL(url); return u.pathname + u.search + u.hash; };
/** A control as the fixer will find it in the HTML. */
const spot = (a) => (a.print ? { css: a.print.css, name: a.print.name || '', hint: a.print.hints || '' } : { css: '', name: '', hint: '' });

/**
 * @typedef {object} Snag
 * @property {keyof typeof SNAGS} what
 * @property {number} turn
 * @property {string} page path of the page, numbers replaced by *
 * @property {string} css the control it happened with, if there is one
 * @property {string} name what it is called on the page
 * @property {string} hint words from its class or its picture, which visitors do not see
 * @property {string} say what the visitor was told, or what it said
 */
/** @param {import('./visit.js').Visit} v @returns {Snag[]} */
export function snagsOf(v) {
  const out = [];
  const add = (what, turn, a, say = '') => out.push({ what, turn, page: kindOf(path(v.turns[turn].url)), ...spot(a || {}), say });
  const pressed = new Map();
  const seen = new Map();
  v.turns.forEach((t, i) => {
    const times = (seen.get(t.state) || 0) + 1;
    seen.set(t.state, times);
    if (times === 4 && t.state) add('circles', i);
    for (const d of t.did) if (!d.ok) add('missed', i, null, d.say);
    for (const a of actsOf(v, i)) {
      if (a.cmd.verb !== 'click' || !a.ok) continue;
      const key = `${path(t.url)} ${a.print?.css}`;
      const n = (pressed.get(key) || 0) + 1;
      pressed.set(key, n);
      if (n === 3) add('again', i, a); else if (n < 3 && a.idle) add('blind', i, a);
    }
  });
  const last = v.turns.length - 1;
  if (!v.ok && last >= 0) add(v.done ? 'unsure' : v.said === 'done' ? 'believed' : /not finished after/.test(v.why) ? 'late' : /in circles/.test(v.why) ? 'circles' : 'lost', last, null, v.why);
  return out;
}

/** nth-of-type(3) and nth-of-type(7) are the same kind of place. */
const place = (css) => css.replace(/:nth-[\w-]+\(\d+\)/g, '').replace(/(#[\w-]*?)\d+\b/g, '$1*');

/**
 * All snags put together by place, the worst first.
 * @param {import('./visit.js').Visit[]} visits
 * @returns {{page: string, css: string, name: string, hint: string, count: number, visits: number, what: Record<string, number>, tasks: string[]}[]}
 */
export function places(visits) {
  const all = new Map();
  visits.forEach((v, k) => {
    for (const s of snagsOf(v)) {
      const key = `${s.page} ${place(s.css)}`;
      const p = all.get(key) || { page: s.page, css: place(s.css), name: s.name, hint: s.hint, count: 0, who: new Set(), what: {}, tasks: new Set() };
      all.set(key, p);
      p.count++;
      p.who.add(k);
      p.what[s.what] = (p.what[s.what] || 0) + 1;
      p.tasks.add(v.task);
    }
  });
  return [...all.values()].map(({ who, tasks, ...p }) => ({ ...p, visits: who.size, tasks: [...tasks] })).sort((a, b) => b.visits - a.visits || b.count - a.count);
}

/**
 * One try, told in a few lines, for the AI that writes the fixes.
 * @param {import('./visit.js').Visit} v @param {string} goal
 */
export function story(v, goal) {
  const steps = [];
  v.turns.forEach((t, i) => {
    const acts = actsOf(v, i);
    const next = v.turns[i + 1];
    let k = 0;
    for (const d of t.did) {
      const a = d.i !== undefined && acts[k] && acts[k].cmd.i === d.i ? acts[k++] : null;
      const at = a?.print ? ` {${a.print.css}${a.print.hints ? ` "${a.print.hints}"` : ''}}` : '';
      const only = d.idle && next && next.state !== t.state ? ' (something did change, but it can only be seen with the eyes)' : '';
      steps.push(`on ${path(t.url)}: ${d.say}${at}${only}`);
    }
  });
  // The same thing twenty times over is one line.
  const short = [];
  for (const s of steps) { const l = short.at(-1); if (l?.s === s) l.n++; else if (short.length > 1 && short.at(-2).s === s) short.at(-2).n++; else short.push({ s, n: 1 }); }
  const end = v.ok ? `It worked, after ${v.steps} looks at the page.` : v.done ? `It HAD worked, but the visitor could not tell: ${v.why}` : `It failed: ${v.why}`;
  const lines = short.length > 24 ? [...short.slice(0, 14), { s: `… ${short.length - 22} more steps …`, n: 1 }, ...short.slice(-8)] : short;
  return `WANTED: ${goal}\n${lines.map(({ s, n }) => `- ${s}${n > 1 ? ` (${n} times)` : ''}`).join('\n') || '- did nothing'}\n${end}`;
}
