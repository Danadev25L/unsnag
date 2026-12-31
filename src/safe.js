/**
 * Two promises, checked on every kept page: people do not notice the fixes,
 * and the fixes do not break any rule for accessible websites.
 */
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { Browser, findChrome } from 'pacenote';
import { looks, styled } from './inside.js';
import { sideBySide } from './app.js';
import { States } from './states.js';

const cut = (s, n) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);

/** Which fix on its own does it? `test` returns what can be seen then, or nothing. */
async function culprits(fixes, test) {
  const found = await sideBySide(fixes.map((f) => () => test(f)), 6);
  return found.map((what, fix) => ({ what, fix })).filter((x) => x.what);
}

/**
 * Compares every page with and without the fixes: all styles and boxes, the style rules that look at
 * names, roles and states, and, if Chrome is on this computer, the picture of the page, dot by dot.
 * @param {import('pacenote').Browser} browser @param {object[]} pages @param {object[]} fixes
 * @param {{pictures?: import('pacenote').Browser | null}} [o]
 * @returns {Promise<{fix: number, text: string, hard: boolean}[]>}
 */
export async function sameLook(browser, pages, fixes, { pictures = null } = {}) {
  if (!fixes.length) return [];
  const calm = { calm: true };
  /** Loads the page once, looks at it, takes the fixes away and looks again. */
  const differs = async (p) => {
    const rules = await p.eval(styled);
    const on = await p.eval(looks);
    await p.eval(() => window.unsnag.off());
    const off = await p.eval(looks);
    const at = on.findIndex((x, i) => x !== off[i]);
    return rules[0] || (at >= 0 ? `an element looks different: ${cut(off[at].split('|')[0], 40)}` : '');
  };
  const out = [];
  const add = (who, page) => { for (const { fix, what } of who) if (!out.some((o) => o.fix === fix)) out.push({ fix, text: `people would notice it on ${page.path}: ${what}`, hard: true }); };
  const found = await States.open(browser, pages, differs, { fixes, ...calm });
  for (const [k, what] of found.entries()) if (what) add(await culprits(fixes, async (f) => (await States.open(browser, [pages[k]], differs, { fixes: [f], ...calm }))[0]), pages[k]);
  if (pictures) {
    const shot = async (some, list) => States.open(pictures, list, async (p) => (await p.screenshot()).toString('base64'), { fixes: some, ...calm });
    const [on, off] = [await shot(fixes, pages), await shot([], pages)];
    for (const [k, page] of pages.entries()) {
      if (on[k] === off[k]) continue;
      // A picture can come out different by itself. Only what is different twice counts.
      const plain = (await shot([], [page]))[0];
      if ((await shot(fixes, [page]))[0] === plain) continue;
      add(await culprits(fixes, async (f) => (await shot([f], [page]))[0] !== plain && 'the picture of the page is a different one'), page);
    }
  }
  return out;
}

/** Chrome for comparing pictures, if there is one on this computer. */
export const painter = async () => (findChrome() ? Browser.launch({ browser: 'chrome' }).catch(() => null) : null);

let source;
const axe = () => (source ||= readFile(createRequire(import.meta.url).resolve('axe-core/axe.min.js'), 'utf8'));

/**
 * Runs axe-core, the checker most tools use, with and without the fixes.
 * @returns {Promise<{notes: {fix: number, text: string, hard: boolean}[], before: number, after: number}>} `before` and `after`: how many things on these pages break a rule
 */
export async function rules(browser, pages, fixes) {
  const code = await axe();
  const found = await States.open(browser, pages, async (p) => {
    await p.eval(code);
    // In here because it needs axe. Contrast is a matter of color, and no fix can change a color.
    const run = () => p.eval(async () => {
      const r = await window.axe.run(document, { runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'best-practice'], rules: { 'color-contrast': { enabled: false } }, resultTypes: ['violations'] });
      return r.violations.flatMap((v) => v.nodes.map((n) => ({ rule: v.id, help: v.help, at: n.target.join(' '), why: (n.failureSummary || '').split('\n').slice(1, 3).map((l) => l.trim()).join('; '), html: n.html.slice(0, 200) })));
    });
    const on = await run();
    /** Which fixes have to do with the element: they set something on it, or on what is around it or inside it. */
    const who = await p.eval((list) => {
      const did = window.unsnag ? window.unsnag.check().filter((c) => c.el && !c.why) : [];
      return list.map((at) => { let el; try { el = document.querySelector(at); } catch { /* not a plain selector */ } if (!el) return []; const own = did.filter((c) => c.el === el); const near = own.length ? own : did.filter((c) => c.el.contains(el) || el.contains(c.el)); return [...new Set(near.map((c) => c.fix))]; });
    }, on.map((v) => v.at));
    if (!fixes.length) return { on, off: on, who };
    await p.eval(() => window.unsnag.off());
    return { on, off: await run(), who };
  }, { fixes });
  const notes = new Map();
  for (const { on, off, who } of found) {
    const old = new Set(off.map((v) => `${v.rule} ${v.at}`));
    on.forEach((v, i) => { if (!old.has(`${v.rule} ${v.at}`)) for (const fix of who[i]) if (!notes.has(`${fix} ${v.rule}`)) notes.set(`${fix} ${v.rule}`, { fix, text: `it breaks a rule for accessible websites (${v.rule}): ${v.help}. ${v.why}. The element is ${v.html}`, hard: true }); });
  }
  const count = (which) => found.reduce((n, f) => n + f[which].length, 0);
  return { notes: [...notes.values()], before: count('off'), after: count('on') };
}
