/**
 * The website with the fixes in it, without touching a single file: a small server that stands
 * in front of it and puts unsnag.js into every page. For looking at the result, for trying it
 * with any AI agent, and for websites whose source is somewhere else.
 */
import { createHash } from 'node:crypto';
import { once } from 'node:events';
import { stat, readFile } from 'node:fs/promises';
import { createServer, request as plain } from 'node:http';
import { request as secure } from 'node:https';
import { createBrotliDecompress, createGunzip, createInflate } from 'node:zlib';
import { build, checked } from './patch.js';

/** Headers that are only meant for the next one in the line. */
const HOP = /^(connection|keep-alive|proxy-.*|te|trailer|transfer-encoding|upgrade)$/;
const UNPACK = { gzip: createGunzip, 'x-gzip': createGunzip, br: createBrotliDecompress, deflate: createInflate };
/** So much of a page is read before it is sent on. Browsers look for the charset in the first 1,024 bytes. */
const [LITTLE, MUCH] = [1024, 65536];

/** Where the script belongs: at the very beginning of the head, before anything else can run. -1 if it is not there (yet). */
export function place(html) {
  let at = -1;
  for (const m of html.matchAll(/<!--[\s\S]*?(?:-->|$)|<!doctype[^>]*>|<html(?:\s[^>]*)?>|<head(?:\s[^>]*)?>|<(?:body|script|title|meta|link|style)\b/gi)) {
    if (/^<!--/.test(m[0])) continue;
    if (!m[0].endsWith('>')) return Math.max(at, 0);
    at = m.index + m[0].length;
    if (/^<head/i.test(m[0])) return at;
  }
  return at;
}

/**
 * A content security policy that lets our script in as well, and nothing else.
 * @param {string} policy @param {string} hash
 */
export function allow(policy, hash) {
  // Several policies in one header are separated by commas. All of them count.
  return policy.split(',').map((one) => {
    const rules = one.split(';').map((r) => r.trim().split(/\s+/)).filter(([name]) => name);
    const find = (name) => rules.find(([n]) => n.toLowerCase() === name);
    const rule = find('script-src-elem') || find('script-src') || find('default-src');
    if (!rule) return one;
    const list = rule.slice(1);
    // Everything inline is allowed. A hash would switch that off.
    if (list.some((s) => /^'unsafe-inline'$/i.test(s)) && !list.some((s) => /^'(nonce-|sha\d+-|strict-dynamic)/i.test(s))) return one;
    const more = [...list.filter((s) => !/^'none'$/i.test(s)), `'sha256-${hash}'`];
    if (/^default-src$/i.test(rule[0])) rules.push(['script-src', ...more]); else rule.splice(1, rule.length, ...more);
    return rules.map((r) => r.join(' ')).join('; ');
  }).join(', ');
}

/** Is this answer a page of its own, and not a piece of HTML that a script asked for to put it into a page? */
function whole(req, html) {
  const dest = req.headers['sec-fetch-dest'];
  if (dest && dest !== 'empty') return /^(document|i?frame|embed|object)$/.test(dest);
  const wants = /text\/html/.test(req.headers.accept || '') && !req.headers['x-requested-with'];
  const page = /^[\s\u00ef\u00bb\u00bf]*(<!--[\s\S]*?-->\s*)*<(!doctype|html|head)\b/i.test(html);
  // With a service worker in between, a page is asked for by a script as well.
  return dest ? wants && page : wants || page;
}

/** The fixes in a file, always in their newest form. A broken file is reported once, and the last good one stays. @param {string} file @param {(text: string) => void} [say] */
export function fresh(file, say = () => {}) {
  let [time, script] = [-1, ''];
  return async () => {
    const now = await stat(file).then((s) => s.mtimeMs, () => 0);
    if (now === time) return script;
    time = now;
    if (!now) { say(`There is no ${file}, so the site is shown as it is.`); script = ''; return script; }
    try { script = build(checked(JSON.parse(await readFile(file, 'utf8')))); } catch (e) { say(`${file}: ${e.message}`); }
    return script;
  };
}

/**
 * @param {string} to address of the website
 * @param {{script: string | (() => string | Promise<string>), port?: number, host?: string, on?: (what: string, data?: any) => void}} o `script` is what `build` makes
 * @returns {Promise<{url: string, close: () => Promise<void>}>}
 */
export async function serve(to, { script, port = 0, host = '127.0.0.1', on = () => {} }) {
  const target = new URL(to);
  const request = target.protocol === 'https:' ? secure : plain;
  const code = typeof script === 'function' ? script : () => script;
  let here = '';
  const ours = (req) => `http://${req.headers.host || new URL(here).host}`;

  /** The same question, asked by us. */
  const ask = (req, more = {}) => {
    const headers = { ...req.headers, host: target.host, 'accept-encoding': 'identity', ...more };
    for (const h of Object.keys(headers)) if (HOP.test(h) && !more[h]) delete headers[h];
    // Many websites only trust questions that come from themselves.
    for (const h of ['origin', 'referer']) if (headers[h]?.startsWith(ours(req))) headers[h] = target.origin + headers[h].slice(ours(req).length);
    return request({ host: target.hostname.replace(/^\[|\]$/g, ''), port: target.port || (target.protocol === 'https:' ? 443 : 80), method: req.method, path: req.url, headers });
  };

  /** Only this computer may use it. A website on the internet cannot reach in through a name that points here. */
  const known = (req) => host !== '127.0.0.1' || /^(localhost|127\.0\.0\.1|\[::1\]|[\w.-]+\.localhost)(:\d+)?$/i.test(req.headers.host || '');

  const back = (req, res) => {
    const headers = {};
    for (const [h, v] of Object.entries(res.headers)) if (!HOP.test(h) && !/^(strict-transport-security|alt-svc)$/.test(h)) headers[h] = v;
    // Only the very same address: http://localhost:300 is also the beginning of http://localhost:3000.
    if (/^https?:\/\//i.test(headers.location)) { try { const to = new URL(headers.location); if (to.origin === target.origin) headers.location = ours(req) + to.pathname + to.search + to.hash; } catch { /* not an address, so it goes on as it is */ } }
    // Cookies for "Secure" or for another name would not come back to us.
    if (headers['set-cookie']) headers['set-cookie'] = headers['set-cookie'].map((c) => { const s = c.replace(/;\s*domain=[^;]*/gi, ''); return /^__(secure|host)-/i.test(s) ? s : s.replace(/;\s*secure(?=;|$)/gi, '').replace(/;\s*samesite=none/gi, '; SameSite=Lax'); });
    return headers;
  };

  /** Sends the page on, with the script in it. */
  async function page(req, res, out, headers) {
    const packed = String(headers['content-encoding'] || '').toLowerCase().trim();
    const stream = UNPACK[packed] ? res.pipe(UNPACK[packed]()) : res;
    if (stream !== res) res.on('error', (e) => stream.destroy(e));
    let start = Buffer.alloc(0);
    let sent = false;
    /** The first piece is big enough to know where the script goes, or there is no more. */
    const begin = async () => {
      sent = true;
      // As latin1 every byte is one character, whatever the charset is.
      const html = start.toString('latin1');
      const js = whole(req, html) ? (await code()).trim() : '';
      const at = js ? Math.max(0, place(html)) : 0;
      if (js) {
        const type = String(headers['content-type']);
        // The script moves the page's own word about its charset too far down. So we say it.
        const said = /<meta[^>]*?charset\s*=\s*["']?\s*([\w-]+)/i.exec(html.slice(0, LITTLE))?.[1];
        if (!/charset=/i.test(type) && said) headers['content-type'] = `${type.replace(/;?\s*$/, '')}; charset=${said}`;
        const hash = createHash('sha256').update(js).digest('base64');
        for (const h of ['content-security-policy', 'content-security-policy-report-only']) if (headers[h]) headers[h] = allow([headers[h]].flat().join(', '), hash);
        // With new fixes it is a new page.
        delete headers.etag;
        delete headers['last-modified'];
        headers['cache-control'] = 'no-cache';
      }
      if (js || stream !== res) delete headers['content-length'];
      if (stream !== res) delete headers['content-encoding'];
      out.writeHead(res.statusCode, headers);
      out.write(Buffer.from(js ? `${html.slice(0, at)}<script>${js}</script>${html.slice(at)}` : html, 'latin1'));
    };
    for await (const piece of stream) {
      if (sent) { if (!out.write(piece)) await once(out, 'drain'); continue; }
      start = Buffer.concat([start, piece]);
      if (start.length >= MUCH || (start.length >= LITTLE && place(start.toString('latin1')) >= 0)) await begin();
    }
    if (!sent) await begin();
    out.end();
  }

  const server = createServer((req, out) => {
    if (!known(req)) { out.writeHead(403).end('This server is only for the computer it runs on.\n'); return; }
    const up = ask(req);
    const fail = (e) => { on('error', `${req.method} ${req.url}: ${e.message}`); if (out.headersSent) out.destroy(); else out.writeHead(502, { 'content-type': 'text/plain; charset=utf-8' }).end(`${target.origin} does not answer: ${e.message}\n`); };
    up.on('error', fail);
    up.on('response', (res) => {
      const headers = back(req, res);
      const html = /^(text\/html|application\/xhtml\+xml)/i.test(headers['content-type'] || '') && req.method !== 'HEAD' && ![204, 206, 304].includes(res.statusCode) && (!headers['content-encoding'] || UNPACK[String(headers['content-encoding']).toLowerCase().trim()]);
      if (html) { page(req, res, out, headers).catch(fail); return; }
      out.writeHead(res.statusCode, headers);
      out.flushHeaders();
      res.on('error', () => out.destroy());
      res.pipe(out);
    });
    out.on('close', () => up.destroy());
    req.pipe(up);
  });
  // Live connections, such as the ones that reload a page while somebody works on it.
  server.on('upgrade', (req, socket, first) => {
    socket.on('error', () => socket.destroy());
    if (!known(req)) { socket.end('HTTP/1.1 403 Forbidden\r\n\r\n'); return; }
    const up = ask(req, { connection: 'Upgrade', upgrade: req.headers.upgrade });
    up.on('error', () => socket.destroy());
    up.on('response', (res) => { socket.end(`HTTP/1.1 ${res.statusCode} ${res.statusMessage}\r\nconnection: close\r\n\r\n`); res.resume(); });
    up.on('upgrade', (res, line, more) => {
      const raw = res.rawHeaders;
      socket.write(`HTTP/1.1 101 ${res.statusMessage}\r\n${raw.filter((_, i) => i % 2 === 0).map((h, i) => `${h}: ${raw[i * 2 + 1]}`).join('\r\n')}\r\n\r\n`);
      if (more.length) socket.write(more);
      if (first.length) line.write(first);
      line.on('error', () => socket.destroy());
      line.on('close', () => socket.destroy());
      socket.on('close', () => line.destroy());
      socket.pipe(line).pipe(socket);
    });
    up.end();
  });
  await new Promise((ok, no) => { server.once('error', (e) => no(e.code === 'EADDRINUSE' ? new Error(`Port ${port} is taken. Choose another one with --port.`) : e)); server.listen(port, host, ok); });
  here = `http://${host.includes(':') ? `[${host}]` : host}:${server.address().port}`;
  return { url: here, close: () => new Promise((ok) => { server.close(() => ok()); server.closeAllConnections(); }) };
}
