/**
 * The whole thing: visitors try, the places where they got stuck are looked into, fixes are written
 * and checked, and new visitors try again. Only what really helps is kept.
 */
import { Browser, makeAI } from 'pacenote';
import { App, sideBySide } from './app.js';
import { minds } from './config.js';
import { choose, review, write } from './fix.js';
import { exact, untouched } from './judge.js';
import { fits, same } from './patch.js';
import { probe } from './probe.js';
import { painter, rules, sameLook } from './safe.js';
import { places, snagsOf } from './snags.js';
import { States } from './states.js';
import { compare } from './stats.js';
import { visit } from './visit.js';

/** More tasks done is better. If it is the same number, fewer steps are better. */
const better = (a, b) => { const sum = (l, f) => l.reduce((n, v) => n + f(v), 0); const d = sum(a, (v) => v.ok) - sum(b, (v) => v.ok); return d > 0 || (d === 0 && sum(a, (v) => v.steps) < sum(b, (v) => v.steps)); };

/**
 * What every fix gives, how many tries made use of it, and how many kinds of things are left without a name on every kind of page.
 * @param {import('pacenote').Browser} browser @param {object[]} pages @param {object[]} fixes @param {import('./visit.js').Visit[]} visits
 * @returns {Promise<{left: Record<string, number>, named: {hits: number, examples: {path: string, html: string, set: Record<string, string>}[], used: number | null}[]}>} `used` is empty for what cannot be used, such as the name of a group
 */
async function named(browser, pages, fixes, visits) {
  if (!fixes.length) return { left: {}, named: [] };
  const { samples, hits, left } = await review(browser, pages, fixes);
  const offered = new Set(visits.flatMap((v) => v.turns.flatMap((t) => t.fixes.map((x) => x[1]))));
  return { left, named: fixes.map((_, k) => ({ hits: hits[k], examples: samples.filter((s) => s.fix === k).map(({ path, html, set }) => ({ path, html, set })), used: offered.has(k) ? visits.filter((v) => v.used.includes(k)).length : null })) };
}

/** Everything a run needs: a browser, copies of the site, and the AIs. */
export class Crew {
  /**
   * @param {import('./config.js').Config} config
   * @param {{on?: (what: string, data?: any) => void, signal?: AbortSignal, make?: typeof makeAI, browser?: import('pacenote').Browser}} [o]
   */
  static async open(config, { on = () => {}, signal, make = makeAI, browser } = {}) {
    const crew = new Crew();
    Object.assign(crew, { config, on, signal, make, own: !browser, browser: browser || await Browser.launch({ browser: config.browser, say: (text) => on('note', text) }), app: new App(config), clean: new Set(), spent: { calls: 0, in: 0, out: 0, cost: 0 } });
    const { model, fixer, judge } = minds(config);
    Object.assign(crew, { model, fixer: make(fixer, { patience: 900000 }), judge: make(judge) });
    return crew;
  }

  pay(spent) { for (const k in this.spent) this.spent[k] += spent[k] || 0; }
  get broke() { return Boolean(this.config.maxCost) && this.spent.cost >= this.config.maxCost; }

  /** A check that is passed before anybody has done anything proves nothing. Asking costs nothing. @param {import('./config.js').Task[]} tasks */
  async fair(tasks) {
    const { browser, app, signal, config } = this;
    await sideBySide(tasks.filter((t) => exact(t.done)).map((task) => async () => {
      signal?.throwIfAborted();
      const { passed, broken } = await untouched({ browser, app, task });
      if (broken) throw new Error(`"${task.name}": ${broken}`);
      if (passed) throw new Error(`The check of "${task.name}" is passed before anybody has done anything. ${config.site && !config.reset ? 'Either it was done on this site before, then the site has to be put back ("reset" in unsnag.json). Or the check asks' : 'It asks'} for something that is always true.`);
    }), config.parallel);
  }

  /**
   * Sends visitors: every task, as often as "tries" says, each on a fresh copy of the site.
   * @param {{phase: string, tasks: import('./config.js').Task[], fixes?: object[], states?: (task: object) => States | undefined, model?: string, tries?: number}} o
   * @returns {Promise<import('./visit.js').Visit[]>}
   */
  async tour({ phase, tasks, fixes = [], states = () => undefined, model = this.model, tries = this.config.tries }) {
    const { browser, app, judge, signal, config: { steps, live, parallel } } = this;
    const ai = this.make(model, { effort: 'medium' });
    const jobs = Array.from({ length: tries }, () => tasks).flat();
    this.on('tour', { phase, tries: jobs.length, model });
    const visits = await sideBySide(jobs.map((task) => async () => {
      signal?.throwIfAborted();
      const v = await visit({ browser, app, states: states(task), task, ai, judge, fixes, steps, live, signal });
      this.pay(v.spent);
      // The first one who did it shows whether the site forgets it again. If not, the next one would find it done.
      if ((v.ok || v.done) && exact(task.done) && !this.clean.has(task.name)) {
        this.clean.add(task.name);
        if ((await untouched({ browser, app, task })).passed) throw new Error(`The site keeps what visitors do: "${task.name}" is still done when the next one comes, so the numbers would be wrong. Give every visitor a copy with data of its own ("serve" in unsnag.json), or say how to put the site back ("reset").`);
      }
      this.on('visit', { phase, task: v.task, ok: v.ok, why: v.why, steps: v.steps });
      return v;
    }), parallel);
    this.on('toured', { phase, ok: visits.filter((v) => v.ok).length, tries: visits.length, steps: visits.reduce((n, v) => n + v.steps, 0) });
    return visits;
  }

  async close() { await this.app.close(); if (this.own) await this.browser.close(); }
}

/**
 * @typedef {object} Result
 * @property {string} date
 * @property {string} site its address, if it has one that stays
 * @property {{visitor: string, fixer: string, judge: string}} models
 * @property {import('./config.js').Task[]} tasks
 * @property {object[]} fixes
 * @property {Awaited<ReturnType<typeof named>>['named']} named examples for every fix
 * @property {Record<string, number>} left how many kinds of things still have no name, for every kind of page
 * @property {{fix: object, why: string}[]} dropped
 * @property {import('./visit.js').Visit[]} before
 * @property {import('./visit.js').Visit[]} after new tries with the final fixes, that nothing was chosen by
 * @property {ReturnType<typeof compare>} all before and after of all tasks
 * @property {ReturnType<typeof compare> | null} hold the same, only of the tasks the fixer never knew about
 * @property {{ok: number, tries: number, steps: number, fixes: number, kept: boolean}[]} rounds
 * @property {object[]} places where visitors got stuck before
 * @property {import('./probe.js').Proof[]} proofs what the unclear controls do
 * @property {{pages: number, pictures: boolean, axe: {before: number, after: number}}} safe
 * @property {{model: string, before: object[], after: object[], all: ReturnType<typeof compare>}[]} also other AIs
 * @property {{calls: number, in: number, out: number, cost: number}} spent
 * @property {number} ms
 */

/**
 * Makes the website better, or finds out that it cannot.
 * @param {import('./config.js').Config} config from `loadConfig` or `complete`
 * @param {{on?: (what: string, data?: any) => void, signal?: AbortSignal, fixes?: object[], make?: typeof makeAI, browser?: import('pacenote').Browser, pictures?: import('pacenote').Browser | null}} [o] `fixes`: the ones from last time, to go on with
 * @returns {Promise<Result>}
 */
export async function improve(config, o = {}) {
  const t0 = performance.now();
  const crew = await Crew.open(config, o);
  const { browser, app, on, signal } = crew;
  const pictures = o.pictures === undefined ? await painter() : o.pictures;
  try {
    const open = config.tasks.filter((t) => !t.hold);
    const goals = Object.fromEntries(open.map((t) => [t.name, t.goal]));
    /** Pages from tasks the fixer may know about, and pages from the others. The others are only used for the safety checks. */
    const [states, hidden] = [new States(), new States()];
    const keep = (t) => (t.hold ? hidden : states);

    await crew.fair(config.tasks);
    const before = await crew.tour({ phase: 'before', tasks: config.tasks, states: keep });
    const start = { fixes: [], visits: before.filter((v) => goals[v.task]) };
    let best = start;
    let now = start;
    if (o.fixes?.length) {
      now = { fixes: o.fixes, visits: await crew.tour({ phase: 'with the fixes from last time', tasks: open, fixes: o.fixes, states: keep }) };
      if (better(now.visits, best.visits)) best = now;
    }

    const seen = [...start.visits, ...(now === start ? [] : now.visits)];
    const proofs = [];
    const rounds = [];
    let dropped = [];
    for (let r = 1; r <= config.rounds; r++) {
      if (now.visits.every((v) => v.ok && (r > 1 || !snagsOf(v).length))) break;
      if (crew.broke) { on('note', `No more rounds: more than $${config.maxCost} are spent.`); break; }
      on('probing', { pages: states.all.size });
      proofs.push(...await probe({ browser, app, states, visits: seen, known: proofs, live: config.live, parallel: config.parallel }));
      on('probed', { controls: proofs.length });
      const w = await write({ browser, pictures, states, visits: now.visits, goals, proofs, fixes: now.fixes, ai: crew.fixer, checker: crew.judge, on, signal });
      crew.pay(w.spent);
      dropped.push(...w.dropped);
      if (!w.fixes.length || (w.fixes.length === now.fixes.length && w.fixes.every((f, i) => same(f, now.fixes[i])))) { on('note', 'The fixer has no better idea.'); break; }
      const visits = await crew.tour({ phase: `round ${r}`, tasks: open, fixes: w.fixes, states: keep });
      seen.push(...visits);
      now = { fixes: w.fixes, visits };
      const kept = better(visits, best.visits);
      if (kept) best = now;
      rounds.push({ ok: visits.filter((v) => v.ok).length, tries: visits.length, steps: visits.reduce((n, v) => n + v.steps, 0), fixes: w.fixes.length, kept });
      on('round', { round: r, kept, fixes: w.fixes.length });
    }

    // The fixer did not know the pages of the held out tasks. The two promises have to be true there as well.
    let { fixes } = best;
    const pages = [...Map.groupBy([...states.all.values(), ...hidden.all.values()], (s) => s.kind).values()].flatMap((list) => choose(list, 6));
    let axe = { before: 0, after: 0 };
    for (let i = 0; i < 3; i++) {
      const [seenBy, broken] = await Promise.all([sameLook(browser, pages, fixes, { pictures }), rules(browser, pages, fixes)]);
      axe = { before: broken.before, after: broken.after };
      const bad = new Map([...seenBy, ...broken.notes].map((n) => [n.fix, n.text]));
      if (!bad.size) break;
      dropped.push(...[...bad].map(([k, why]) => ({ fix: fixes[k], why })));
      fixes = fixes.filter((_, k) => !bad.has(k));
    }
    on('safe', { pages: pages.length, pictures: Boolean(pictures), axe });

    // New visitors for the final numbers. They did not take part in choosing the fixes, so they cannot flatter them.
    const after = fixes.length ? await crew.tour({ phase: 'after', tasks: config.tasks, fixes, states: () => undefined }) : before;
    const also = [];
    for (const model of config.also) {
      if (!fixes.length || crew.broke) break;
      const b = await crew.tour({ phase: `before, ${model}`, tasks: config.tasks, model });
      const a = await crew.tour({ phase: `after, ${model}`, tasks: config.tasks, model, fixes });
      also.push({ model, before: b, after: a, all: compare(b, a) });
    }
    const held = new Set(config.tasks.filter((t) => t.hold).map((t) => t.name));
    const only = (list) => list.filter((v) => held.has(v.task));
    dropped = dropped.filter((d, i) => !fixes.some((f) => same(f, d.fix)) && dropped.findIndex((x) => same(x.fix, d.fix)) === i);
    return {
      date: new Date().toISOString(), site: config.site, models: { visitor: crew.model, fixer: crew.fixer.model, judge: crew.judge.model }, tasks: config.tasks, fixes, ...await named(browser, pages, fixes, after), dropped, before, after,
      all: compare(before, after), hold: held.size ? compare(only(before), only(after)) : null, rounds, places: places(before), proofs,
      safe: { pages: pages.length, pictures: Boolean(pictures), axe }, also, spent: crew.spent, ms: Math.round(performance.now() - t0),
    };
  } finally { await crew.close(); if (o.pictures === undefined) await pictures?.close(); }
}

/**
 * @typedef {object} Check
 * @property {{task: string, hold: boolean, tries: boolean[], ok: boolean, steps: number, why: string, was: string, lost: boolean}[]} tasks
 *   `was`: how it went when the fixes were made, such as "3/3". `lost`: it worked then, and does not any more
 * @property {{fix: object, page: string}[]} stale fixes that find nothing any more on a page they are made for, while something new has no name there
 * @property {number} rate share of the tasks that work
 * @property {object[]} visits
 * @property {{calls: number, in: number, out: number, cost: number}} spent
 * @property {string} model
 */
/**
 * Only tries, with the fixes there are. For looking after a website once it works.
 *
 * An AI sometimes fails for no reason. So what goes wrong is tried again, as often as "tries" says,
 * and only what never works counts as broken.
 * @param {import('./config.js').Config} config @param {{fixes: object[], proof?: {tasks?: Record<string, [string, string]>, lost?: Record<string, string>, left?: Record<string, number>}}} patch
 * @param {{on?: (what: string, data?: any) => void, signal?: AbortSignal, make?: typeof makeAI, browser?: import('pacenote').Browser, bare?: boolean}} [o] `bare`: without the fixes, but measured against the same proof
 * @returns {Promise<Check>}
 */
export async function check(config, { fixes: all, proof }, { bare = false, ...o } = {}) {
  const crew = await Crew.open(config, o);
  const fixes = bare ? [] : all;
  try {
    const states = new States();
    const visits = [];
    await crew.fair(config.tasks);
    let left = config.tasks;
    for (let n = 1; n <= config.tries && left.length; n++) {
      visits.push(...await crew.tour({ phase: n > 1 ? 'once more' : fixes.length ? 'with the fixes' : 'without fixes', tasks: left, fixes, tries: 1, states: () => states }));
      left = left.filter((t) => !visits.some((v) => v.task === t.name && v.ok));
    }
    const tasks = config.tasks.map((t) => {
      const mine = visits.filter((v) => v.task === t.name);
      const ok = mine.some((v) => v.ok);
      const was = proof?.lost?.[t.name] || proof?.tasks?.[t.name]?.[1] || '';
      const [good, of] = was.split('/').map(Number);
      return { task: t.name, hold: Boolean(t.hold), tries: mine.map((v) => v.ok), ok, steps: mine.at(-1)?.steps || 0, why: ok ? '' : mine.at(-1)?.why || '', was, lost: !ok && (!was || good * 2 >= of) };
    });
    // A page has changed when a fix finds nothing there, and more things have no name than at the time of the fixes.
    // Only the first of the two is true for a list that happens to be empty. All this can be seen without an AI.
    const pages = [...Map.groupBy([...states.all.values()], (s) => s.kind).values()].flatMap((list) => choose(list, 6));
    const stale = [];
    if (fixes.length && pages.length) {
      const { hits, left } = await review(crew.browser, pages, fixes);
      fixes.forEach((fix, k) => {
        if (hits[k] || !fix.page || fix.page === '*') return;
        const page = pages.find((p) => fits(fix.page, p.path) && (left[p.kind] || 0) > (proof?.left?.[p.kind] || 0));
        if (page) stale.push({ fix, page: page.path });
      });
    }
    return { tasks, stale, rate: tasks.length ? tasks.filter((t) => t.ok).length / tasks.length : 1, visits, spent: crew.spent, model: crew.model };
  } finally { await crew.close(); }
}
