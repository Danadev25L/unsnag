/**
 * A first look, without any AI: goes through the website and lists what an AI agent cannot
 * make sense of. It costs nothing, takes seconds and changes nothing, since it only reads.
 */
import { Browser } from 'pacenote';
import { App, enter } from './app.js';
import { build, kindOf } from './patch.js';
import { things } from './view.js';

/** What can be unclear about something one can use, in words for people. The worst first. */
export const UNCLEAR = {
  role: 'can be clicked, but nothing says so',
  write: 'can be written in, but nothing says so',
  name: 'has no name',
  field: 'a field, but it does not say for what',
  mouse: 'only shows up under the mouse',
  state: 'is switched on or chosen, but only its look says so',
  sign: 'is only called by a sign',
};

/** Addresses that are files, or that do something as soon as they are opened. */
const LEAVE = /\.(pdf|zip|gz|dmg|exe|msi|png|jpe?g|gif|svg|webp|ico|mp[34]|webm|csv|xlsx?|docx?|pptx?|xml|json|rss|atom|ics|txt)$|(^|[/._=-])(log-?out|sign-?out|abmelden|delete|remove|destroy|unsubscribe|add|buy|checkout|download|export|print)([/._=&-]|$)/i;
const page = (url) => { const u = new URL(url); return u.pathname + u.search + (/^#!?\//.test(u.hash) ? u.hash : ''); };

/**
 * Walks through a website, link by link, and looks at every kind of page once or twice.
 * @template T
 * @param {import('pacenote').Browser} browser
 * @param {string} site
 * @param {(page: import('pacenote').Page, at: {path: string, kind: string, title: string}) => Promise<T>} job
 * @param {{start?: string[], max?: number, twins?: number, code?: string, fixes?: object[], plain?: boolean, parallel?: number, signal?: AbortSignal}} [o]
 *   `max`: how many pages at most. `twins`: how many of one kind. `code`: runs before every page, for example to log in
 * @returns {Promise<{path: string, kind: string, title: string, out: T}[]>}
 */
export async function crawl(browser, site, job, { start = ['/'], max = 12, twins = 2, code = '', fixes = [], plain = true, parallel = 6, signal } = {}) {
  const home = new URL(site).origin;
  const queue = [];
  const seen = new Set();
  const often = new Map();
  const out = [];
  const add = (url) => {
    let u;
    try { u = new URL(url, `${home}/`); } catch { return; }
    if (u.origin !== home || LEAVE.test(u.pathname + u.search)) return;
    const at = page(u.href);
    if (!seen.has(at)) { seen.add(at); queue.push(at); }
  };
  /** Numbers are the same kind of page, and so are, after a few of them, all pages in one folder. */
  const room = (at) => {
    const kind = kindOf(at);
    const folder = kind.replace(/[^/]+\/?$/, '');
    const some = folder.length > 1 ? `${folder} ${kind.split('/').length}` : '';
    if ((often.get(kind) || 0) >= twins || (some && (often.get(some) || 0) > twins)) return false;
    for (const k of [kind, some]) if (k) often.set(k, (often.get(k) || 0) + 1);
    return true;
  };
  const one = async (at) => {
    const p = await browser.newPage({ plain, after: fixes.length ? [build({ fixes })] : [] });
    try {
      await enter(p, site, code);
      const { status, title, url } = await p.goto(home + at);
      if (status >= 400 || new URL(url).origin !== home) return null;
      const links = await p.eval(() => [...document.querySelectorAll('a[href]')].map((a) => a.href)).catch(() => []);
      const path = page(url);
      return { path, kind: kindOf(path), title, links, out: await job(p, { path, kind: kindOf(path), title }) };
    } finally { await p.close(); }
  };
  for (const s of start) add(new URL(s, `${home}/`).href);
  while (queue.length && out.length < max) {
    signal?.throwIfAborted();
    const now = [];
    while (queue.length && now.length < Math.min(parallel, max - out.length)) { const at = queue.shift(); if (room(at)) now.push(at); }
    const got = await Promise.all(now.map((at) => one(at).catch((e) => ({ path: at, error: e }))));
    if (!out.length && got.length && got.every((g) => !g || g.error)) throw got.find((g) => g?.error)?.error || new Error(`${home}${now[0]} cannot be opened.`);
    for (const g of got) if (g && !g.error && !out.some((o) => o.path === g.path)) { for (const l of g.links) add(l); delete g.links; out.push(g); }
  }
  return out;
}

/** What is unclear about one control. */
function unclear(c) {
  const out = [];
  const says = /[\p{L}\p{N}]/u.test(c.name);
  if (c.role === 'clickable') out.push('role');
  else if (c.bare) out.push('write');
  else if (!says && !c.name) out.push(/^(textbox|searchbox|password|combobox|listbox|spinbutton|slider|date|time|file|color|checkbox|radio|switch)$/.test(c.role) ? 'field' : 'name');
  else if (!says) out.push('sign');
  if (c.by) out.push('mouse');
  if (c.mark) out.push('state');
  return out;
}

/** The selector people would write: the classes of the element, another attribute that says something, or how it stands in the page. */
function short(c) {
  const [open, tag] = /^<([\w-]+)[^>]*>?/.exec(c.html) || ['', ''];
  const cls = / class="([^"]+)"/.exec(open)?.[1].trim().split(/\s+/).filter((x) => x !== c.mark).slice(0, 2).map((x) => `.${x}`).join('');
  if (cls) return tag + cls;
  const [, attr] = / ((?:id|name|type|href|title|data-(?!un-)[\w-]+)="(?!\d*")[^"]{1,30}")/.exec(open) || [];
  return attr ? `${tag}[${attr}]` : c.css.split(' > ').slice(-2).join(' > ');
}

/**
 * @typedef {object} Finding
 * @property {keyof typeof UNCLEAR} what
 * @property {number} count how many of them
 * @property {string[]} pages kinds of pages it is on
 * @property {string} find what it is, as a selector
 * @property {string} name what it is called, if it is called anything
 * @property {string} html one of them
 * @property {string} path where this one is
 * @property {string} mark the class that says it is on
 */
/**
 * @typedef {object} Scan
 * @property {string} site
 * @property {{path: string, title: string, controls: number, clear: number}[]} pages
 * @property {Finding[]} findings
 * @property {number} controls how many things to use there are
 * @property {number} clear how many of them say what they are
 */
/** @param {import('pacenote').Browser} browser @param {string} site @param {Parameters<typeof crawl>[3]} [o] @returns {Promise<Scan>} */
export const look = async (browser, site, o = {}) => ({ site, ...tally(await crawl(browser, site, things, o)) });

/** Counts what is unclear. @param {{path: string, kind: string, title: string, out: any[]}[]} pages @returns {Omit<Scan, 'site'>} */
export function tally(pages) {
  const all = new Map();
  let [total, clear] = [0, 0];
  const list = pages.map(({ path, kind, title, out }) => {
    let good = 0;
    for (const c of out) {
      const what = unclear(c);
      if (!what.length) good++;
      for (const w of what) {
        const key = `${w} ${c.kind} ${w === 'sign' ? c.name : ''}`;
        const f = all.get(key) || { what: w, count: 0, pages: new Set(), find: short(c), name: c.name, html: c.html, path, mark: w === 'state' ? c.mark : '' };
        f.count++;
        f.pages.add(kind);
        all.set(key, f);
      }
    }
    total += out.length;
    clear += good;
    return { path, title, controls: out.length, clear: good };
  });
  const rank = Object.keys(UNCLEAR);
  const findings = [...all.values()].map((f) => ({ ...f, pages: [...f.pages] })).sort((a, b) => rank.indexOf(a.what) - rank.indexOf(b.what) || b.count - a.count);
  return { pages: list, findings, controls: total, clear };
}

/**
 * The same with everything it needs: starts the site if there is a command for it, and a browser.
 * @param {{site?: string, serve?: string, folder?: string, cwd?: string, enter?: string, browser?: string, tasks?: {start?: string}[]}} config an address is enough
 * @param {{browser?: import('pacenote').Browser, fixes?: object[], pages?: number, signal?: AbortSignal, on?: (what: string, data?: any) => void}} [o]
 * @returns {Promise<Scan>}
 */
export async function scan(config, { browser, fixes = [], pages = 12, signal, on = () => {} } = {}) {
  const app = new App({ cwd: process.cwd(), ...config, keep: true, reset: '' });
  const own = browser ? null : await Browser.launch({ browser: config.browser, say: (text) => on('note', text) });
  // An address with a path is where people come in.
  const first = config.site ? new URL(config.site) : null;
  const start = [...new Set([...(first ? [first.pathname + first.search + first.hash] : ['/']), ...(config.tasks || []).map((t) => t.start || '/')])];
  try { return await app.use((site) => look(browser || own, site, { start, max: pages, code: config.enter, fixes, signal })); } finally { await app.close(); await own?.close(); }
}
