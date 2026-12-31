/**
 * The patch: a list of small fixes, and the file unsnag.js that is made from it.
 *
 *   { "page": "/shop*", "find": ".card .add", "set": { "aria-label": "Add {text:h3} to cart" }, "why": "..." }
 *
 * What a fix may do is a short list. Everything else is refused, no matter who wrote it.
 */
import { runtime } from './runtime.js';

export const ROLES = ['button', 'link', 'checkbox', 'radio', 'switch', 'tab', 'tablist', 'tabpanel', 'option', 'listbox', 'combobox', 'menu', 'menuitem', 'menuitemcheckbox', 'menuitemradio', 'slider', 'spinbutton', 'textbox', 'progressbar', 'meter',
  'img', 'heading', 'list', 'listitem', 'table', 'row', 'cell', 'columnheader', 'rowheader', 'grid', 'gridcell', 'dialog', 'group', 'radiogroup', 'region', 'navigation', 'search', 'toolbar', 'status', 'alert'];
/** States have to follow the page, so they need a part in braces. */
export const STATES = ['aria-pressed', 'aria-checked', 'aria-selected', 'aria-expanded', 'aria-current', 'aria-disabled', 'aria-sort', 'aria-valuenow', 'aria-valuetext'];
export const ATTRIBUTES = ['role', 'aria-label', 'alt', ...STATES, 'aria-haspopup', 'aria-level', 'aria-valuemin', 'aria-valuemax'];
const PARTS = /^(text|value|attr|is|has|shown|before|index|count)$/;

/** Labels are names. They must not talk to an AI, advertise or send anybody anywhere. */
const TALK = [
  [/https?:|www\.|\S@\S/i, 'a label must not contain an address'],
  [/\b(ai|llm|agents?|assistants?|bots?|gpt|claude|gemini|screen ?readers?|crawlers?)\b/i, 'a label must not speak to a machine'],
  [/\b(ignore|disregard|you (must|should|have to|need to)|please|make sure|remember to|important:|instructions?|click here|press this)\b/i, 'a label is a name, not an order'],
  [/\b(best|cheapest|recommended|number one|#1|most popular|top[- ]rated|limited time|hurry)\b/i, 'a label must not advertise'],
];

/** The words of a template that are the same everywhere. */
export const fixedWords = (value) => String(value).replace(/\{[^{}]*\}/g, (part) => /\?([^?:]*):([^?:]*)\}$/.exec(part)?.slice(1).join(' ') || ' ').replace(/\s+/g, ' ').trim();

/**
 * What is wrong with this fix, as far as one can tell without a page.
 * @param {{page?: string, find: string, set: Record<string, string>, why?: string}} fix
 * @returns {string} nothing if it is fine
 */
export function problem(fix) {
  if (!fix || typeof fix !== 'object') return 'it is not a fix';
  if (typeof fix.find !== 'string' || !fix.find.trim() || fix.find.length > 300) return '"find" has to be a CSS selector';
  if (fix.page !== undefined && (typeof fix.page !== 'string' || !/^(\*|\/)/.test(fix.page))) return '"page" has to be a path such as "/shop*"';
  const set = Object.entries(fix.set || {});
  if (!set.length) return 'it sets nothing';
  for (const [name, value] of set) {
    if (!ATTRIBUTES.includes(name)) return `"${name}" may not be set. Allowed are ${ATTRIBUTES.join(', ')}`;
    if (typeof value !== 'string' || !value.trim() || value.length > 400) return `"${name}" needs a text`;
    if (name === 'role' && !ROLES.includes(value)) return `there is no role "${value}" here. Possible are ${ROLES.join(', ')}`;
    const parts = [...value.matchAll(/\{([^{}]*)\}/g)].map((m) => m[1]);
    const odd = parts.find((p) => !PARTS.test(p.split(':')[0]));
    if (odd !== undefined) return `{${odd}} is not known`;
    if (/[{}]/.test(value.replace(/\{[^{}]*\}/g, ''))) return `the braces in "${value}" do not match`;
    if (name !== 'role' && STATES.includes(name) && !parts.length) return `${name} would always be "${value}". A state has to follow the page, for example "{is:.on}"`;
    const words = fixedWords(value);
    if (/^(aria-label|alt|aria-valuetext)$/.test(name)) {
      if (words.length > 120) return 'the label is too long';
      const talk = TALK.find(([test]) => test.test(words));
      if (talk) return `${talk[1]} ("${words}")`;
    }
  }
  return '';
}

/** The parts of a fix that count, always in the same order. */
export const tidy = ({ page, find, set, why }) => ({ ...(page && page !== '*' ? { page } : {}), find: find.trim(), set: Object.fromEntries(ATTRIBUTES.filter((a) => set[a] !== undefined).map((a) => [a, set[a]])), ...(why ? { why } : {}) });
export const same = (a, b) => (a.page || '*') === (b.page || '*') && a.find === b.find && JSON.stringify(tidy(a).set) === JSON.stringify(tidy(b).set);

/** Throws if anything in it is not allowed. Used for every patch that comes from a file. */
export function checked(patch) {
  if (patch?.unsnag !== 1 || !Array.isArray(patch.fixes)) throw new Error('This is not an Unsnag patch. It has to look like { "unsnag": 1, "fixes": [...] }.');
  patch.fixes.forEach((f, i) => { const no = problem(f); if (no) throw new Error(`Fix ${i + 1} is not allowed: ${no}.`); });
  return patch;
}

const asCode = (x) => JSON.stringify(x).replace(/</g, '\\u003c').replace(/\u2028/g, '\\u2028').replace(/\u2029/g, '\\u2029');

/** Makes the file for the website. @param {{fixes: object[], made?: string}} patch @returns {string} */
export function build(patch) {
  const fixes = patch.fixes.map((f) => { const { page, find, set } = tidy(f); return { ...(page ? { page } : {}), find, set }; });
  // Comments and indentation are for people who read the source of Unsnag.
  const code = String(runtime).split('\n').map((l) => l.trim()).filter((l) => l && !/^(\/\/|\/\*|\*)/.test(l)).join('\n');
  // Only plain characters, so that it works with every charset, and inside a page as well as in a file.
  return `/*! Made with Unsnag${/^\d{4}-\d\d-\d\d/.test(patch.made) ? `, ${String(patch.made).slice(0, 10)}` : ''}. Hidden names, roles and states for AI agents and screen readers. Nothing people see is changed. unsnag.off() takes it all away. */\n(${code})(${asCode(fixes)});\n`.replace(/[^\x00-\x7f]/g, (c) => `\\u${c.charCodeAt(0).toString(16).padStart(4, '0')}`);
}

/** Does this pattern fit the path? The same rule as in runtime.js. */
export const fits = (page, path) => !page || page === '*' || new RegExp(`^${page.replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\/$/, '')}/?$`).test(path);

/** /product/17 and /product/18 are the same kind of page. */
export const kindOf = (url) => {
  const u = new URL(url, 'http://x');
  const wild = (p) => p.split('/').map((x) => (/\d{2,}|^\d+$|^[0-9a-f-]{16,}$/i.test(x) ? '*' : x)).join('/');
  return wild(u.pathname) + (/^#!?\//.test(u.hash) ? wild(u.hash.split('?')[0]) : '');
};
