/**
 * Copies of the website. Every visitor gets a fresh one, so what the first one bought
 * is not in the cart of the second one.
 */
import { spawn } from 'node:child_process';
import { createServer } from 'node:net';
import { host } from './static.js';

const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
const freePort = () => new Promise((ok, no) => { const s = createServer(); s.once('error', no); s.listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => ok(port)); }); });

/**
 * Nothing that was started may stay behind, no matter how Unsnag ends. So a tiny shell waits next to it,
 * with a line to us. When we are gone, the line breaks, and it stops everything that was started.
 */
const WATCH = 'read -r _; kill -9 -- "-$GROUP"';
function watch(pid) {
  if (!pid || process.platform === 'win32') return () => {};
  const w = spawn('/bin/sh', ['-c', WATCH, 'unsnag-watch'], { env: { PATH: process.env.PATH, GROUP: String(pid) }, detached: true, stdio: ['pipe', 'ignore', 'ignore'] });
  w.on('error', () => {});
  w.stdin.on('error', () => {});
  w.unref();
  w.stdin.unref();
  return () => w.kill('SIGKILL');
}

/** A key that the GitHub Action was given for Unsnag is not for the website under test, nor for the packages it uses. */
function outside() {
  const { UNSNAG_KEEPS, ...env } = process.env;
  if (UNSNAG_KEEPS) delete env[UNSNAG_KEEPS];
  return env;
}

/** Starts something in a shell, and is able to stop all of it again. */
function start(command, { cwd, env }) {
  const child = spawn(command, { shell: true, cwd, env: { ...outside(), ...env }, detached: true, stdio: ['ignore', 'pipe', 'pipe'] });
  const relax = watch(child.pid);
  let log = '';
  for (const s of [child.stdout, child.stderr]) s.on('data', (d) => { log = (log + d).slice(-4000); });
  const kill = (signal) => { try { process.kill(-child.pid, signal); } catch { /* already gone */ } };
  const gone = new Promise((ok) => { child.once('exit', ok); child.once('error', ok); });
  return {
    child, gone, log: () => log.trim(),
    stop: async () => {
      kill('SIGTERM');
      // The clock is stopped as well, or it would hold up the end of the whole program.
      let clock;
      await Promise.race([gone, new Promise((ok) => { clock = setTimeout(ok, 1500); })]);
      clearTimeout(clock);
      kill('SIGKILL');
      relax();
    },
  };
}

/** Waits until the copy answers. */
async function ready(url, p, patience) {
  const end = Date.now() + patience;
  for (;;) {
    try { await (await fetch(url, { redirect: 'manual', signal: AbortSignal.timeout(5000) })).arrayBuffer(); return; } catch { /* not yet */ }
    if (p.child.exitCode !== null) throw new Error(`The site stopped right after its start.\n${p.log()}`);
    if (Date.now() > end) throw new Error(`The site did not answer on ${url} within ${patience / 1000} seconds. Does it use {port} or PORT?\n${p.log()}`);
    await sleep(25);
  }
}

export class App {
  /** @param {import('./config.js').Config} config */
  constructor(config) { this.config = config; this.spare = []; this.all = new Set(); this.closed = false; }

  async #copy() {
    const { serve, cwd } = this.config;
    // Two copies can be given the same free port in the same moment. Then one of them simply tries again.
    for (let i = 0; ; i++) {
      const port = await freePort();
      const p = start(serve.replaceAll('{port}', String(port)), { cwd, env: { PORT: String(port) } });
      const url = `http://127.0.0.1:${port}`;
      try { await ready(url, p, 60000); } catch (e) { await p.stop(); if (i < 1 && /EADDRINUSE|in use/i.test(e.message)) continue; throw e; }
      const copy = { url, stop: async () => { this.all.delete(copy); await p.stop(); } };
      this.all.add(copy);
      return copy;
    }
  }

  /** Files are the same for everybody. What visitors change stays in their own browser. */
  async #files(folder) {
    const { url, close } = await host(folder);
    const copy = { url, stop: async () => { this.all.delete(copy); await close(); } };
    this.all.add(copy);
    return copy;
  }

  /** Runs `job` with the address of a site that nobody has used yet. */
  async use(job) {
    const { site, serve, folder, keep, reset, cwd } = this.config;
    if (site || folder || keep) {
      const url = site || (await (this.one ||= folder ? this.#files(folder) : this.#copy())).url;
      if (reset) {
        if (/^\/|^https?:/.test(reset)) { const r = await fetch(new URL(reset, url)); if (!r.ok) throw new Error(`"reset" did not work: ${reset} answered ${r.status}`); } else {
          const p = start(reset, { cwd, env: { SITE: url } });
          const code = await p.gone;
          await p.stop();
          if (code) throw new Error(`"reset" did not work: ${p.log() || `exit code ${code}`}`);
        }
      }
      return job(url);
    }
    if (!serve) throw new Error('There is no site to visit.');
    // The next copy starts while this one is in use, so nobody has to wait for it.
    const copy = await (this.spare.shift() || this.#copy());
    if (!this.closed && this.spare.length < 2) { const next = this.#copy(); next.catch(() => {}); this.spare.push(next); }
    try { return await job(copy.url); } finally { await copy.stop(); }
  }

  async close() {
    this.closed = true;
    await Promise.allSettled(this.spare);
    await Promise.all([...this.all].map((c) => c.stop()));
  }
}

/** Where visitors may go: this website, and others that belong to it. On copies they press everything, and nobody wants that to happen to a stranger's website. */
export function realm(site, hosts = []) {
  const { hostname } = new URL(site);
  const own = ['localhost', '127.0.0.1', '[::1]'];
  return [...(own.includes(hostname) ? own : [hostname]), ...hosts];
}

/** Brings a new visitor through the door: whatever has to be done before the site can be used, such as a login. */
export async function enter(page, site, code) {
  if (!code) return;
  await page.goto(site);
  await page.eval(`(async () => { ${code} })()`).catch((e) => { throw new Error(`"enter" did not work: ${e.message}`); });
}

/** Runs jobs side by side, at most `n` at once, and keeps their order. */
export async function sideBySide(jobs, n) {
  const out = [];
  let at = 0;
  await Promise.all(Array.from({ length: Math.min(n, jobs.length) }, async () => { while (at < jobs.length) { const i = at++; out[i] = await jobs[i](); } }));
  return out;
}
