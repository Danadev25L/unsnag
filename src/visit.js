/**
 * One visitor, one task, one fresh copy of the site.
 */
import { Agent } from 'pacenote';
import { enter, realm } from './app.js';
import { exact, judge } from './judge.js';
import { build } from './patch.js';
import { view, VISITOR } from './view.js';

/** Which of these elements has something from which fix? Runs inside the page. */
const owners = (refs) => { const known = new Map(refs.map((i) => [window.__pacenote.elementOf(i), i])); return window.unsnag.check().filter((c) => !c.why && known.has(c.el)).map((c) => [known.get(c.el), c.fix]); };

/** The page in parts: scrolling goes to the next one, a new page starts at the top. */
function reader(states, page, turns, fixed) {
  let done = 0;
  let part = 0;
  let parts = 1;
  return async (s) => {
    for (; done < s.acts.length; done++) {
      const a = s.acts[done];
      if (a.moved) part = 0; else if (a.cmd.verb === 'scroll') part = Math.max(0, Math.min(parts - 1, part + (/up|top/i.test(a.cmd.value || '') ? -1 : 1)));
    }
    const v = view(s.snap, { part });
    ({ part, parts } = v);
    turns.push({ url: s.where.url, title: s.where.title, state: states ? await states.take(page, s.snap) : '', acts: s.acts.length, fixes: fixed ? await page.eval(owners, s.snap.nodes.filter((n) => n.i && !n.off).map((n) => n.i)).catch(() => []) : [] });
    return v;
  };
}

/**
 * @typedef {object} Visit
 * @property {string} task its name
 * @property {boolean} ok
 * @property {string} why what went wrong
 * @property {boolean} done it had worked, but the visitor did not know and gave up or went on
 * @property {string} answer
 * @property {string} model
 * @property {number} steps how often the AI had to think
 * @property {{url: string, title: string, state: string, acts: number, did: object[], fixes: [number, number][]}[]} turns `fixes`: element and the fix that is on it
 * @property {object[]} acts everything that was done, for repeating it
 * @property {number[]} used the fixes on the controls it pressed or filled in
 * @property {{calls: number, in: number, out: number, cost: number}} spent
 * @property {object} trace for the replay
 */

/**
 * @param {{browser: import('pacenote').Browser, app: import('./app.js').App, states?: import('./states.js').States, task: import('./config.js').Task, ai: object, judge: object, fixes?: object[], steps?: number, live?: boolean, signal?: AbortSignal, on?: (event: any) => void}} o
 * @returns {Promise<Visit>}
 */
export async function visit(o) {
  for (let again = 0; ; again++) {
    const r = await o.app.use((site) => once(o, site));
    if (!r.broken) return r;
    // An AI that does not answer is no fault of the website, so this try does not count.
    if (again >= 2 || o.signal?.aborted) throw new Error(`${o.ai.model} does not answer: ${r.broken}`);
  }
}

async function once({ browser, app, states, task, ai, judge: judgeAI, fixes = [], steps = 20, live = false, signal, on }, site) {
  const page = await browser.newPage({ plain: true, after: fixes.length ? [build({ fixes })] : [] });
  // The fixes follow a change of the page a moment later. On a slow computer the visitor would look before that, and blame the fixes.
  const index = page.index.bind(page);
  if (fixes.length) page.index = async (...a) => { await page.eval(() => window.unsnag.check().length).catch(() => {}); return index(...a); };
  const turns = [];
  let broken = '';
  let session;
  const look = reader(states, page, turns, fixes.length > 0);
  const asked = { model: ai.model, ask: (q) => ai.ask(q).catch((e) => { broken = e.message || 'no answer'; throw e; }) };
  try {
    await enter(page, site, app.config.enter);
    const r = await new Agent({
      page, start: new URL(task.start || '/', site).href, ai: asked, strong: false, trails: false, check: false, allow: live ? 'none' : 'all', only: realm(site, app.config.hosts),
      system: VISITOR, view: (s) => { session = s; return look(s); }, maxSteps: steps, signal, on,
    }).run(task.goal);
    const { trace, spent } = r;
    if (!broken && !turns.length) throw new Error(`${new URL(task.start || '/', site).href} could not be opened: ${r.why}${/not on the list/.test(r.why) ? '. If it belongs to your website, add it to "hosts" in unsnag.json' : ''}`);
    const end = () => judge(page, task, { answer: r.answer, told: session.told, site, ai: judgeAI });
    const verdict = broken ? null : r.ok ? await end() : { ok: false, why: r.why };
    if (verdict?.spent) for (const k in verdict.spent) spent[k] += verdict.spent[k];
    // Who gives up may have been successful without knowing it. Asking the website that costs nothing.
    const done = !broken && !r.ok && exact(task.done) && (await end().catch(() => null))?.ok === true;
    turns.forEach((t, i) => { t.did = trace.steps[i]?.did || []; });
    const acts = session?.acts || [];
    const used = turns.flatMap((t, i) => acts.slice(t.acts, turns[i + 1]?.acts).filter((a) => a.ok).flatMap((a) => t.fixes.filter(([n]) => n === a.cmd.i).map(([, fix]) => fix)));
    trace.goal = task.goal;
    trace.result = { ...trace.result, ok: Boolean(verdict?.ok), why: verdict?.why };
    return { task: task.name, ok: Boolean(verdict?.ok), why: verdict?.why || '', done, said: r.ok ? 'done' : 'fail', answer: r.answer, model: ai.model, steps: r.turns, turns, acts, used: [...new Set(used)], spent, ms: r.ms, trace, broken };
  } finally { await page.close(); }
}
