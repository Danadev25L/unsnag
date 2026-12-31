/** Where is the website? People say it in many ways: an address, a port, a folder, a command. */
import { readdir, readFile, stat } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { isPrivate } from 'pacenote';
import { App } from './app.js';

const what = (path) => stat(path).then((s) => (s.isDirectory() ? 'folder' : 'file'), () => '');
const json = (path) => readFile(path, 'utf8').then(JSON.parse).catch(() => null);

/** These take the port as --port. All others are told by the variable PORT. */
const PORT = /(^|[\s/&|;])(vite|vitest|astro|next|nuxt|nuxi|ng|webpack|react-router|remix|gatsby|docusaurus|storybook|vue-cli-service|parcel|vinxi|vitepress|vuepress|rsbuild|rspack|quasar|ember|eleventy|wrangler|hugo|jekyll)(?=\s|$)/;

/**
 * How the project in this folder is started, as far as one can tell by looking.
 * @param {string} folder @returns {Promise<{serve: string} | {folder: string} | null>}
 */
export async function guess(folder) {
  const files = await readdir(folder).catch(() => []);
  const scripts = (files.includes('package.json') && (await json(join(folder, 'package.json')))?.scripts) || {};
  const name = ['dev', 'start', 'serve', 'preview'].find((n) => scripts[n]);
  if (name) {
    const [run, more] = files.includes('pnpm-lock.yaml') ? ['pnpm run', ''] : files.includes('yarn.lock') ? ['yarn', ''] : files.some((f) => /^bun\.lockb?$/.test(f)) ? ['bun run', ''] : ['npm run', '-- '];
    return { serve: `${run} ${name}${PORT.test(scripts[name]) ? ` ${more}--port {port}` : ''}` };
  }
  for (const at of ['.', 'dist', 'build', 'out', 'public', '_site', 'docs']) if (await what(join(folder, at, 'index.html')) === 'file') return { folder: at };
  return null;
}

/**
 * What somebody means who writes this.
 * @param {string} text @param {string} [cwd]
 * @returns {Promise<{site: string} | {folder: string} | {serve: string, cwd?: string}>}
 */
export async function source(text, cwd = process.cwd()) {
  const t = text.trim();
  if (/^https?:\/\//i.test(t)) return { site: t };
  const path = resolve(cwd, t);
  const is = await what(path);
  if (is === 'folder') {
    // The folder of a project is no website yet. It has to be started.
    const g = await guess(path);
    if (!g) throw new Error(`There is no index.html in ${t}, and no package.json that says how to start it. Give the command that starts your site, in quotes.`);
    return g.serve ? { serve: g.serve, ...(path === resolve(cwd) ? {} : { cwd: t }) } : { folder: g.folder === '.' ? t : join(t, g.folder) };
  }
  if (is === 'file') {
    if (/\.html?$/i.test(t)) return { folder: dirname(t) };
    if (/\.[cm]?[jt]s$|\.py$|\.rb$|\.php$|\.go$/i.test(t)) throw new Error(`${t} is a program. Give the whole command that starts it, in quotes, such as "${/\.py$/i.test(t) ? 'python3' : 'node'} ${t}".`);
    if (/\.\w+$/.test(t) && !/\.(sh|bat|cmd|exe)$/i.test(t)) throw new Error(`${t} is a file and no website.`);
  }
  if (/\.html?$/i.test(t) && !/\s/.test(t)) throw new Error(`There is no file ${t}.`);
  const port = /^:?(\d{2,5})(?=\/|$)/.exec(t);
  if (port) return { site: `http://localhost:${port[1]}${t.slice(port[0].length)}` };
  const host = /^(localhost|\[[\da-f:.]+\]|[\w-]+(?:\.[\w-]+)+)(?::\d+)?(?=[/?#]|$)/i.exec(t);
  if (host && !/\s/.test(t)) return { site: `${isPrivate(host[1].replace(/^\[|\]$/g, '')) ? 'http' : 'https'}://${t}` };
  return { serve: t };
}

/**
 * Starts the site twice at the same time, before any money is spent.
 * @param {import('./config.js').Config} config with "serve"
 * @returns {Promise<{two: boolean, ms: number, why: string}>} `two`: visitors can have copies of their own. `ms`: how long one needs to start
 */
export async function tryOut(config) {
  const app = new App({ ...config, keep: false });
  const t0 = Date.now();
  let ms = 0;
  try {
    await app.use(async () => { ms = Date.now() - t0; await app.use(async () => {}); });
    return { two: true, ms, why: '' };
  } catch (e) {
    if (!ms) throw e;
    return { two: false, ms, why: e.message };
  } finally { await app.close(); }
}
