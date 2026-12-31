/**
 * Unsnag: a website that fixes itself for AI agents.
 *
 *   import { improve, loadConfig, save } from 'unsnag';
 *   const config = await loadConfig('unsnag.json');
 *   const result = await improve(config);
 *   console.log(result.all.before.ok, 'of', result.all.before.tries, '→', result.all.after.ok);
 *   await save(result, config);
 */
export { check, Crew, improve } from './loop.js';
export { complete, loadConfig, minds } from './config.js';
export { draft, written } from './init.js';
export { crawl, look, scan, UNCLEAR } from './scan.js';
export { guess, source, tryOut } from './source.js';
export { ATTRIBUTES, build, checked, problem, ROLES, STATES } from './patch.js';
export { fresh, serve } from './proxy.js';
export { apply } from './apply.js';
export { briefly, html, markdown, odds, patchOf, save, state } from './report.js';
export { chance, compare } from './stats.js';
export { App } from './app.js';
export { visit } from './visit.js';
export { view, VISITOR } from './view.js';
