/**
 * Writes the fixes into the HTML files of a website, so that it needs no extra script.
 * That works for everything that is always true. What has to follow the page, such as "switched on",
 * stays with unsnag.js.
 *
 * A browser finds out which tag gets which name. It is written into exactly this tag, and not
 * one other character of the file is changed.
 */
import { readdir, readFile, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { extname, join, relative, sep } from 'node:path';
import { build, fits, STATES } from './patch.js';
import { TYPES } from './static.js';

const MARK = 'data-un-at';
/** What stands in here is text, even if it looks like a tag. */
const RAW = /^(script|style|textarea|title|xmp|iframe|noembed|noframes)$/;
/** What a page needs to look right. Scripts are not among it. */
const LOOKS = /\.(css|svg|png|jpe?g|gif|webp|avif|woff2?|ttf)$/i;

/**
 * All start tags of an HTML file, with their places in the text.
 * @param {string} html
 * @returns {{name: string, from: number, after: number, end: number, attrs: {name: string, from: number, to: number}[]}[]}
 *   `after`: behind the name. `end`: where a new attribute can be put
 */
export function tags(html) {
  const out = [];
  const open = /<!--[\s\S]*?(?:-->|$)|<[!?/][^>]*>|<([a-z][^\s/>]*)/gi;
  const attr = /[\s/]*([^\s/>][^\s/>=]*)(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+))?/y;
  for (let m = open.exec(html); m; m = open.exec(html)) {
    if (!m[1]) continue;
    const tag = { name: m[1].toLowerCase(), from: m.index, after: open.lastIndex, end: open.lastIndex, attrs: [] };
    for (attr.lastIndex = tag.after; ;) {
      const a = attr.exec(html);
      if (!a) break;
      tag.end = attr.lastIndex;
      tag.attrs.push({ name: a[1].toLowerCase(), from: a.index + a[0].indexOf(a[1]), to: attr.lastIndex });
    }
    out.push(tag);
    const close = html.indexOf('>', tag.end);
    open.lastIndex = close < 0 ? html.length : close + 1;
    if (RAW.test(tag.name)) { const end = new RegExp(`</${tag.name}(?=[\\s/>])`, 'gi'); end.lastIndex = open.lastIndex; const e = end.exec(html); open.lastIndex = e ? e.index : html.length; }
  }
  return out;
}

const escaped = (s) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');

/** Puts attributes into tags. @param {string} html @param {{at: number, attr: string, now: string}[]} changes `at` is where the tag begins */
export function put(html, changes) {
  const all = new Map(tags(html).map((t) => [t.from, t]));
  const edits = changes.map(({ at, attr, now }) => {
    const t = all.get(at);
    const old = t.attrs.find((a) => a.name === attr);
    return old ? { from: old.from, to: old.to, text: `${attr}="${escaped(now)}"` } : { from: t.end, to: t.end, text: ` ${attr}="${escaped(now)}"` };
  });
  let out = html;
  // From the end to the beginning, so that the places before stay right. Several for one tag keep their order.
  for (const e of edits.map((e, i) => ({ ...e, i })).sort((a, b) => b.from - a.from || b.i - a.i)) out = out.slice(0, e.from) + e.text + out.slice(e.to);
  return out;
}

/** Can it be written down once and for all? */
export const lasting = (fix) => !Object.entries(fix.set).some(([a, v]) => STATES.includes(a) || /^aria-value/.test(a) || /\{(is|has|shown|value):/.test(v));

/** All HTML files in a folder. */
async function find(folder) {
  const out = [];
  for (const e of await readdir(folder, { withFileTypes: true })) {
    if (/^(\.|node_modules$)/.test(e.name)) continue;
    const path = join(folder, e.name);
    if (e.isDirectory()) out.push(...await find(path)); else if (/\.html?$/i.test(e.name)) out.push(path);
  }
  return out.sort();
}

/** about.html is also /about, and index.html is the folder itself. */
const paths = (file) => { const p = `/${file.split(sep).join('/')}`; return [p, p.replace(/\.html?$/i, ''), ...(/(^|\/)index\.html?$/i.test(p) ? [p.replace(/index\.html?$/i, '')] : [])]; };

/**
 * @param {string} folder with the HTML files of the website
 * @param {{page?: string, find: string, set: Record<string, string>}[]} fixes
 * @param {{browser: import('pacenote').Browser, write?: boolean}} o without `write` nothing is changed
 * @returns {Promise<{files: {file: string, changes: {at: number, line: number, tag: string, attr: string, was: string | null, now: string}[], text: string}[], odd: string[], left: object[], unused: object[]}>}
 *   `odd`: files that could not be read. `left`: fixes that need unsnag.js. `unused`: fixes that fit nothing in these files
 */
export async function apply(folder, fixes, { browser, write = false }) {
  const [now, left] = [fixes.filter(lasting), fixes.filter((f) => !lasting(f))];
  const used = new Set();
  const odd = [];
  const pages = new Map();
  const server = createServer(async (req, res) => {
    let path = new URL(req.url, 'http://x').pathname;
    try { path = decodeURIComponent(path); } catch { /* a name such as "100%.png" stays as it is */ }
    if (pages.has(path)) { res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }).end(pages.get(path)); return; }
    const file = join(folder, path);
    // Only from this folder.
    if (!LOOKS.test(file) || relative(folder, file).startsWith('..')) { res.writeHead(404).end(); return; }
    const data = await readFile(file).catch(() => null);
    if (data) res.writeHead(200, { 'content-type': TYPES[extname(file).toLowerCase()] }).end(data); else res.writeHead(404).end();
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const site = `http://127.0.0.1:${server.address().port}`;

  const one = async (file) => {
    const name = relative(folder, file);
    let html;
    try { html = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(await readFile(file)); } catch { odd.push(name); return null; }
    const mine = now.filter((f) => paths(name).some((p) => fits(f.page, p)));
    if (!mine.length) return null;
    // Every tag gets its place as a mark. A second "type" does not count, so no script runs.
    let marked = '';
    let at = 0;
    for (const t of tags(html)) { marked += `${html.slice(at, t.after)} ${MARK}="${t.from}"${t.name === 'script' ? ' type="un/off"' : ''}`; at = t.after; }
    const path = encodeURI(paths(name)[0]);
    pages.set(decodeURIComponent(path), marked + html.slice(at));
    const page = await browser.newPage({ after: [build({ fixes: mine.map(({ find, set }) => ({ find, set })) })] });
    let list;
    try {
      await page.goto(site + path);
      list = await page.eval((mark) => {
        const got = window.unsnag.list();
        const by = new Map(window.unsnag.check().filter((c) => c.el && !c.why).map((c) => [`${c.el.getAttribute(mark)} ${c.attr}`, c.fix]));
        return got.map(({ el, attr, was, now }) => ({ at: el.getAttribute(mark), attr, was, now, fix: by.get(`${el.getAttribute(mark)} ${attr}`) }));
      }, MARK);
    } finally { await page.close(); }
    // What the browser has added by itself, such as <tbody>, is not in the file.
    const changes = list.filter((c) => c.at !== null).map((c) => ({ ...c, at: Number(c.at) })).sort((a, b) => a.at - b.at);
    if (!changes.length) return null;
    for (const c of changes) if (mine[c.fix]) used.add(mine[c.fix]);
    const text = put(html, changes);
    if (write) await writeFile(file, text);
    const all = new Map(tags(html).map((t) => [t.from, t]));
    return { file: name, text, changes: changes.map(({ at: a, attr, was, now: value }) => ({ at: a, line: html.slice(0, a).split('\n').length, tag: `${html.slice(a, all.get(a).end).replace(/\s+/g, ' ').slice(0, 120)}>`, attr, was, now: value })) };
  };
  const files = [];
  try { for (const file of await find(folder)) { const f = await one(file); if (f) files.push(f); } } finally { server.closeAllConnections(); server.close(); }
  return { files, odd, left, unused: now.filter((f) => !used.has(f)) };
}
