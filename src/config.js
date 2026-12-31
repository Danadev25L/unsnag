/**
 * unsnag.json: which site, and what people come to do there.
 *
 *   {
 *     "serve": "node server.js --port {port}",
 *     "tasks": [
 *       { "goal": "Put two blue mugs into the cart", "done": { "at": "/cart", "text": "Blue mug × 2" } },
 *       { "goal": "Save the green tea for later", "done": "The wish list shows the green tea" }
 *     ]
 *   }
 */
import { readFile } from 'node:fs/promises';
import { dirname, resolve } from 'node:path';
import { FAST, isPrivate, STRONG, usable } from 'pacenote';

/**
 * @typedef {object} Done An exact check. All parts of it have to be true.
 * @property {string} [at] open this path first
 * @property {string | string[]} [text] has to be readable on the page
 * @property {string | string[]} [not] must not be readable on the page
 * @property {string} [url] path the visitor has to be on, * stands for anything
 * @property {string} [js] JavaScript that has to be true on the page
 * @property {string} [answer] has to be part of the answer. /.../ is a regular expression
 * @property {string} [see] a sentence that has to be true, checked by an AI from what people can read on the page
 */
/**
 * @typedef {object} Task
 * @property {string} goal what a person would ask an AI agent to do
 * @property {string | Done} done how to tell that it worked: an exact check, or a sentence that an AI checks
 * @property {string} [name]
 * @property {string} [start] path to begin at, the front page if not set
 * @property {boolean} [hold] a task that only counts at the end and is never shown to the AI that writes the fixes
 */
/**
 * @typedef {object} Config
 * @property {string} [site] address of a running site
 * @property {string} [serve] command that starts a copy of the site. {port} is filled in, and PORT is set
 * @property {string} [folder] folder with the finished files of a static site
 * @property {boolean} [keep] use one copy for all tries instead of a fresh one each time
 * @property {string} [reset] path to open, or command to run, that puts the site back to the start
 * @property {string} [enter] JavaScript that runs on the first page before every visit, for example to log in
 * @property {string} [cwd] folder for these commands, next to unsnag.json if not set
 * @property {string[]} [hosts] other websites that belong to this one, such as the one for paying. Visitors go nowhere else
 * @property {Task[]} tasks
 * @property {number} [tries] tries per task, 3 if not set
 * @property {number} [rounds] how often the fixes may be improved, 3 if not set
 * @property {number} [steps] steps a visitor may take, 20 if not set
 * @property {number} [parallel] visitors at the same time, 6 if not set
 * @property {number} [maxCost] no new round is started once this many dollars are spent
 * @property {string} [model] the AI that visits
 * @property {string[]} [also] other AIs that visit before and after, to see that the fixes help them as well
 * @property {string} [fixer] the AI that writes the fixes
 * @property {string} [judge] the AI that reads the results
 * @property {'lightpanda' | 'chrome'} [browser] what the visitors use, lightpanda if not set
 * @property {string} [patch] where the fixes are kept, unsnag.patch.json if not set
 * @property {string} [out] folder for the results, .unsnag if not set
 */

export const KEYS = ['site', 'serve', 'folder', 'keep', 'reset', 'enter', 'cwd', 'hosts', 'tasks', 'tries', 'rounds', 'steps', 'parallel', 'maxCost', 'model', 'also', 'fixer', 'judge', 'browser', 'patch', 'out', '$schema'];
export const TASK = ['name', 'goal', 'start', 'done', 'hold'];
export const DONE = ['at', 'text', 'not', 'url', 'js', 'answer', 'see'];
/** The numbers, and how small they may be. */
const LEAST = { tries: 1, rounds: 0, steps: 1, parallel: 1, maxCost: 0 };

/** Which AI does what. Somebody who has only one uses it for everything. @param {{model?: string, fixer?: string, judge?: string}} c */
export function minds({ model = FAST, fixer, judge }) {
  const strong = usable(STRONG) ? STRONG : model;
  return { model, fixer: fixer || strong, judge: judge || strong };
}

/** Puts in what is not set, and says clearly what is wrong. @param {Config} c @param {{dir?: string, live?: boolean, file?: string}} [o] `file`: what to call it in an error @returns {Config} */
export function complete(c, { dir = process.cwd(), live = false, file = 'unsnag.json' } = {}) {
  const wrong = (why) => { throw new Error(`${file}: ${why}`); };
  if (!c || typeof c !== 'object') wrong('it has to be a JSON object');
  const odd = Object.keys(c).find((k) => !KEYS.includes(k));
  if (odd) wrong(`"${odd}" is not known. Possible are ${KEYS.slice(0, -1).join(', ')}`);
  for (const [k, least] of Object.entries(LEAST)) if (c[k] !== undefined && !(typeof c[k] === 'number' && c[k] >= least && (k === 'maxCost' || Number.isInteger(c[k])))) wrong(`"${k}" has to be a number from ${least} on, not ${JSON.stringify(c[k])}`);
  const mute = ['site', 'serve', 'folder', 'cwd', 'patch', 'out'].find((k) => c[k] !== undefined && typeof c[k] !== 'string');
  if (mute) wrong(`"${mute}" has to be a text, not ${JSON.stringify(c[mute])}`);
  if (c.tasks !== undefined && !Array.isArray(c.tasks)) wrong('"tasks" has to be a list');
  if (c.hosts !== undefined && !(Array.isArray(c.hosts) && c.hosts.every((h) => typeof h === 'string' && URL.canParse(/^https?:\/\//.test(h) ? h : `https://${h}`)))) wrong(`"hosts" has to be a list of websites, such as ["pay.example.com"], not ${JSON.stringify(c.hosts)}`);
  if (c.browser && !/^(lightpanda|chrome)$/.test(c.browser)) wrong(`"browser" can be lightpanda or chrome, not "${c.browser}"`);
  if (!c.site && !c.serve && !c.folder) wrong('it needs "site" (an address), "serve" (a command that starts the site) or "folder" (with the files of a static site)');
  const site = c.site ? c.site.replace(/\/+$/, '') : '';
  let front = '/';
  if (site) {
    let u;
    try { u = new URL(c.site); } catch { wrong(`"${site}" is not an address`); }
    front = u.pathname + u.search + u.hash;
    if (!isPrivate(u.hostname) && !live) throw new Error(`${u.hostname} is a public website. Unsnag clicks on everything it does not understand, so use a copy on your own computer. If it is your site and you know that nothing can break, add --live. Buttons that pay, delete or send are left alone then.`);
  }
  const tasks = (c.tasks || []).map((t, i) => {
    const at = `task ${i + 1}`;
    if (!t?.goal) wrong(`${at} has no "goal"`);
    const strange = Object.keys(t).find((k) => !TASK.includes(k));
    if (strange) wrong(`${at}: "${strange}" is not known. Possible are ${TASK.join(', ')}`);
    if (!t.done) wrong(`${at} has no "done". Say how to tell that it worked, for example { "text": "Thank you" } or a sentence`);
    if (typeof t.done === 'object') { const no = Object.keys(t.done).find((k) => !DONE.includes(k)); if (no) wrong(`${at}: "${no}" is not known in "done". Possible are ${DONE.join(', ')}`); }
    return { start: front, ...t, name: t.name || (t.goal.length > 60 ? `${t.goal.slice(0, 59)}…` : t.goal) };
  });
  const twice = tasks.find((t, i) => tasks.findIndex((x) => x.name === t.name) !== i);
  if (twice) wrong(`two tasks are called "${twice.name}"`);
  return { tries: 3, rounds: 3, steps: 20, parallel: c.reset || (c.keep && c.serve && !c.site) ? 1 : 6, also: [], ...c, site, front, live, tasks, cwd: resolve(dir, c.cwd || '.'), folder: c.folder ? resolve(dir, c.folder) : '', patch: resolve(dir, c.patch || 'unsnag.patch.json'), out: resolve(dir, c.out || '.unsnag') };
}

/**
 * @param {string} [path]
 * @param {{over?: Partial<Config>, from?: {site?: string, serve?: string, folder?: string}, live?: boolean}} [o] `over` counts more than the file. `from`: another place where the same website is, such as a preview
 */
export async function loadConfig(path = 'unsnag.json', o = {}) {
  let text;
  try { text = await readFile(path, 'utf8'); } catch { throw new Error(`There is no ${path} here. Make one with: unsnag init <site>`); }
  let c;
  try { c = JSON.parse(text); } catch (e) { throw new Error(`${path} is not valid JSON: ${e.message}`); }
  if (o.from && c && typeof c === 'object') { const { site, serve, folder, keep, ...rest } = c; c = { ...rest, ...o.from }; }
  return complete({ ...c, ...o.over }, { dir: dirname(resolve(path)), live: o.live, file: path });
}
