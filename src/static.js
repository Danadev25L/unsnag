/** A folder with finished files as a website, answered the way static hosts do it. */
import { readFile, stat } from 'node:fs/promises';
import { createServer } from 'node:http';
import { extname, join, relative, resolve } from 'node:path';

export const TYPES = {
  '.html': 'text/html; charset=utf-8', '.htm': 'text/html; charset=utf-8', '.css': 'text/css; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.mjs': 'text/javascript; charset=utf-8', '.json': 'application/json', '.webmanifest': 'application/manifest+json', '.xml': 'application/xml', '.txt': 'text/plain; charset=utf-8', '.md': 'text/plain; charset=utf-8',
  '.svg': 'image/svg+xml', '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.gif': 'image/gif', '.webp': 'image/webp', '.avif': 'image/avif', '.ico': 'image/x-icon', '.woff': 'font/woff', '.woff2': 'font/woff2', '.ttf': 'font/ttf', '.wasm': 'application/wasm', '.pdf': 'application/pdf', '.mp4': 'video/mp4', '.webm': 'video/webm', '.mp3': 'audio/mpeg',
};

const file = async (path) => { const s = await stat(path).catch(() => null); return s?.isFile() ? path : ''; };

/**
 * /about is about.html or about/index.html. An address without a file is the page 404.html, or, in an
 * app that makes its addresses by itself, the start page.
 * @param {string} folder @param {string} path @returns {Promise<{path: string, status: number}>}
 */
export async function find(folder, path) {
  const root = resolve(folder);
  let at;
  try { at = join(root, decodeURIComponent(path)); } catch { return { path: '', status: 400 }; }
  const out = relative(root, at);
  if (/^\.\.([/\\]|$)/.test(out) || out.split(/[/\\]/).some((p) => /^\.(?!well-known$)./.test(p))) return { path: '', status: 404 };
  const hit = await file(at) || await file(`${at.replace(/[/\\]$/, '')}.html`) || await file(join(at, 'index.html'));
  if (hit) return { path: hit, status: 200 };
  if (extname(at)) return { path: '', status: 404 };
  const lost = await file(join(root, '404.html'));
  return lost ? { path: lost, status: 404 } : { path: await file(join(root, 'index.html')), status: 200 };
}

/** @param {string} folder @returns {Promise<{url: string, close: () => Promise<void>}>} */
export async function host(folder) {
  if (!(await stat(folder).catch(() => null))?.isDirectory()) throw new Error(`There is no folder ${folder}.`);
  const server = createServer(async (req, res) => {
    const { pathname, search } = new URL(req.url, 'http://x');
    const { path, status } = await find(folder, pathname);
    if (!path) { res.writeHead(status === 200 ? 404 : status, { 'content-type': 'text/plain' }).end('Not found\n'); return; }
    // Without the slash at the end, addresses inside of the page would point to the wrong place.
    if (/[/\\]index\.html$/.test(path) && status === 200 && !/(\/|\.html?)$/.test(pathname) && await file(join(resolve(folder), decodeURIComponent(pathname), 'index.html'))) { res.writeHead(301, { location: `${pathname}/${search}` }).end(); return; }
    const data = await readFile(path).catch(() => null);
    if (!data) { res.writeHead(500).end(); return; }
    res.writeHead(status, { 'content-type': TYPES[extname(path).toLowerCase()] || 'application/octet-stream', 'content-length': data.length, 'cache-control': 'no-cache' }).end(req.method === 'HEAD' ? undefined : data);
  });
  await new Promise((ok, no) => { server.once('error', no); server.listen(0, '127.0.0.1', ok); });
  return { url: `http://127.0.0.1:${server.address().port}`, close: () => new Promise((ok) => { server.close(() => ok()); server.closeAllConnections(); }) };
}
