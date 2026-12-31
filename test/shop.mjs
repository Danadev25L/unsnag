/** Three tasks in the demo shop, the fixes that make them possible, and a visitor who only goes by names. */
import { fileURLToPath } from 'node:url';

export const DEMO = fileURLToPath(new URL('../demo', import.meta.url));

const state = (js) => ({ js: `fetch('/state.json').then((r) => r.json()).then((s) => ${js})` });
export const SAVE = { name: 'save', goal: 'Save the iron-on patch for later.', done: { at: '/saved', text: ['Iron-on patch', 'Silk thread'] } };
export const GIFT = { name: 'gift', start: '/bag', goal: 'Have my things wrapped as a gift.', done: state('s.gift === true') };
export const TAPE = { name: 'tape', start: '/bag', hold: true, goal: 'I need four rolls of hem tape instead of two.', done: state('s.bag.some((l) => l.id === 9 && l.n === 4)') };

export const HEART = { page: '/', find: '.card .ib[data-do="save"]', set: { role: 'button', 'aria-label': 'Save {text:h3} for later', 'aria-pressed': '{is:.on}' }, why: 'A heart without a name' };
export const WRAP = { page: '/bag', find: '.sw[data-do="gift"]', set: { role: 'switch', 'aria-label': 'Wrap it as a gift', 'aria-checked': '{is:.on}' }, why: 'A switch without a name' };
export const MORE = { page: '/bag', find: '.ib[data-do="count"][data-by="1"]', set: { role: 'button', 'aria-label': 'One more {text:.grow b}' }, why: 'A plus without a name' };
/** Nobody needs this one for a task, but it is a real button, so axe counts it. A clickable <div> without a name is no mistake for axe. */
export const ADD = { page: '*', find: 'button[data-do="add"]', set: { 'aria-label': 'Put {text:h3} in the bag' }, why: 'A button without a name' };

/** A fix the way the AI has to write it. */
export const wrote = ({ page = '*', find, set, why = '' }) => ({ page, find, set: Object.entries(set).map(([attribute, value]) => ({ attribute, value })), why });

/** Knows what to press by its name. If nothing has this name, it tries something without one, and gives up. Reads the pages of Unsnag's visitors, and the notes of Pacenote that `init` uses. */
export function goes(text) {
  const task = text.split('\n')[0];
  const [name, times] = /iron-on/.test(task) ? ['Save Iron-on patch for later', 1] : /gift/.test(task) ? ['Wrap it as a gift', 1] : ['One more Hem tape', 2];
  const did = (text.match(/^\d+\. clicked/gm) || []).length;
  const it = new RegExp(`"${name}"[^\\n]*\\[ref=(\\d+)\\]`).exec(text)?.[1] || new RegExp(`\\[(\\d+)\\] switch ${name}`).exec(text)?.[1];
  if (it) return did < times ? `click ${it}` : 'done it is done';
  const blank = /- generic \[ref=(\d+)\] \[cursor=pointer\]/.exec(text)?.[1];
  return did || !blank ? 'fail nothing here says what it does' : `click ${blank}`;
}
