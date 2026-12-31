/**
 * Every page a visitor saw is kept as one frozen HTML file. Fixes are checked against these files:
 * fast, without the website, and always with the same result.
 */
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { freeze, trim } from './inside.js';
import { build, kindOf } from './patch.js';
import { usable } from './view.js';

/** A frozen page has no scripts. What listened to clicks before still counts as something to press. */
const LISTEN = `document.addEventListener('DOMContentLoaded', () => { for (const e of document.querySelectorAll('[data-un-click]')) e.addEventListener('click', () => {}); });`;
/** An empty picture. Where a picture is missing, a browser writes its `alt`, and on the real website nobody sees that. */
const BLANK = Buffer.from('R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7', 'base64');
const bare = (html) => html.replace(/ data-un(-click)?="[^"]*"/g, '');

export class States {
  constructor() { this.all = new Map(); }

  /**
   * Keeps the page as it is now and returns its id. The same page is only kept once.
   * @param {import('pacenote').Page} page @param {object} snap what the visitor was shown
   * @param {boolean} [tried] it was not a visitor who got here, but the prober
   */
  async take(page, snap, tried = false) {
    const all = usable(snap);
    const html = await page.eval(freeze, all.map((n) => n.i)).catch(() => '');
    if (!html) return '';
    const u = new URL(snap.url);
    const path = u.pathname + u.search + u.hash;
    const id = createHash('sha256').update(kindOf(path)).update(bare(html)).digest('hex').slice(0, 12);
    if (!this.all.has(id)) this.all.set(id, { id, path, kind: kindOf(path), title: snap.title, seen: 0, html, controls: all.map(({ i, r, n, s }) => ({ i, r, n, s })) });
    if (!tried) this.all.get(id).seen++;
    return id;
  }

  get(id) { return this.all.get(id); }

  /**
   * Opens frozen pages again, side by side.
   * @template T
   * @param {import('pacenote').Browser} browser
   * @param {object[]} states
   * @param {(page: import('pacenote').Page, state: object) => Promise<T>} job
   * @param {{fixes?: object[], plain?: boolean, before?: string[], calm?: boolean}} [o] `calm` stops all movement on the page
   * @returns {Promise<T[]>}
   */
  static async open(browser, states, job, { fixes = [], plain = true, before = [], calm = false } = {}) {
    const files = new Map();
    const server = createServer((req, res) => {
      const html = files.get(req.headers.host);
      // The frozen page answers under its own path. Pictures are empty, everything else is not there any more.
      if (/^image\//.test(req.headers.accept || '')) { res.writeHead(200, { 'content-type': 'image/gif' }).end(BLANK); return; }
      if (!html || !/text\/html|^\*\/\*$|^$/.test(req.headers.accept || '') || /\.(png|jpe?g|gif|svg|webp|ico|css|js|woff2?)(\?|$)/i.test(req.url)) { res.writeHead(404).end(); return; }
      res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }).end(html);
    });
    await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
    const { port } = server.address();
    const out = [];
    let at = 0;
    const one = async () => {
      while (at < states.length) {
        const k = at++;
        const s = states[k];
        // Every page needs an address of its own, so that they do not mix: 127.0.0.1, 127.0.0.2 and so on would need setting up, names do not.
        const host = `s${k}.localhost:${port}`;
        files.set(host, calm ? s.html.replace('</head>', '<style>*,*::before,*::after{animation:none!important;transition:none!important;caret-color:transparent!important}</style></head>') : s.html);
        const page = await browser.newPage({ plain, before, after: [LISTEN, ...(fixes.length ? [build({ fixes })] : [])] });
        try { await page.goto(`http://${host}${s.path}`); out[k] = await job(page, s); } finally { await page.close(); }
      }
    };
    try { await Promise.all(Array.from({ length: Math.min(8, states.length) }, one)); } finally { server.closeAllConnections(); server.close(); }
    return out;
  }

  /** The HTML of a frozen page, shortened for an AI. */
  static async trimmed(browser, states, max, care = () => []) { return States.open(browser, states, (p, s) => p.eval(trim, max, care(s))); }
}
