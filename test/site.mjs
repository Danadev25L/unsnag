/** Small websites for the tests, and one browser for all of them. */
import { createServer } from 'node:http';
import { after } from 'node:test';
import { Browser } from 'pacenote';
import { build } from '../src/patch.js';

export const page = (body, { title = 'Test', style = '', script = '' } = {}) => `<!doctype html><html lang="en"><head><title>${title}</title><style>${style}</style></head><body>${body}${script ? `<script>${script}</script>` : ''}</body></html>`;

/** @param {Record<string, string | ((req: object, body: string) => string | {status?: number, type?: string, text?: string, headers?: object})>} pages */
export async function site(pages) {
  const server = createServer(async (req, res) => {
    let body = '';
    for await (const c of req) body += c;
    const hit = pages[`${req.method} ${req.url}`] ?? pages[req.url] ?? pages[req.url.split('?')[0]] ?? pages['*'];
    const r = typeof hit === 'function' ? hit(req, body) : hit;
    if (r === undefined) { res.writeHead(404, { 'content-type': 'text/html' }).end(page('<h1>Nothing here</h1>', { title: '404' })); return; }
    const { status = 200, type = 'text/html; charset=utf-8', text = '', headers = {} } = typeof r === 'string' ? { text: r } : r;
    res.writeHead(status, { 'content-type': type, ...headers }).end(text);
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  return { url: `http://127.0.0.1:${server.address().port}`, close: () => new Promise((ok) => { server.closeAllConnections(); server.close(ok); }) };
}

let one;
export const browser = () => (one ||= Browser.launch({ browser: process.env.TEST_BROWSER || 'lightpanda' }));
after(async () => { if (one) await (await one).close(); });

/** Opens some HTML with a patch in it. */
export async function open(html, fixes = [], { path = '/', plain = true } = {}) {
  const s = await site({ '*': () => html });
  const p = await (await browser()).newPage({ plain, after: fixes.length ? [build({ fixes })] : [] });
  await p.goto(s.url + path);
  const done = p.close.bind(p);
  p.close = async () => { await done(); await s.close(); };
  p.attrs = (sel, name) => p.eval((q, n) => [...document.querySelectorAll(q)].map((e) => e.getAttribute(n)), sel, name);
  p.report = () => p.eval(() => window.unsnag.check().map(({ fix, attr, now, why }) => ({ fix, attr, now, why })));
  p.wait = (ms = 60) => new Promise((ok) => setTimeout(ok, ms));
  return p;
}

/** An AI that follows a script: gets the question, returns the text of the answer, or an object if JSON was asked for. */
export function scripted(reply, model = 'scripted') {
  const seen = [];
  return { model, seen, ask: async (q) => { seen.push(q); const a = await reply(q); return { text: typeof a === 'string' ? a : JSON.stringify(a), json: typeof a === 'string' ? undefined : a, in: 100, out: 10, cached: 0, cost: 0.001, ms: 1, model }; } };
}
