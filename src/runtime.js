/**
 * This function runs INSIDE the website. Its source text and the fixes together make up the
 * file unsnag.js, so it may not use anything from outside itself.
 *
 * It sets hidden names, roles and states (role, alt, aria-...) and keeps them true while the
 * page changes. It never touches what people see: no text, no style, no focus, no clicks.
 * The rules for that are checked here as well, on every element, so that a selector that one
 * day hits something else does no harm.
 *
 * @param {{page?: string, find: string, set: Record<string, string>}[]} FIXES
 */
export function runtime(FIXES) {
  if (window.unsnag) return;
  const D = document;
  const clean = (s) => String(s ?? '').replace(/[\s\u00a0\u200b-\u200f\ufeff]+/g, ' ').trim();
  const flat = (s) => String(s).toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
  const cut = (s, n) => (s.length > n ? `${s.slice(0, n - 1).trimEnd()}…` : s);
  const seen = (el) => clean(el.innerText ?? el.textContent);

  /** Elements with a meaning of their own. Their role is never changed. */
  const NATIVE = 'a[href],button,input,select,textarea,summary,option,h1,h2,h3,h4,h5,h6,label,form,main,nav,fieldset,dialog,iframe,video,audio';
  /** Things to press. None of them may stand inside another one. */
  const PRESS = /^(button|link|tab|option|checkbox|radio|switch|menuitem\w*|slider|spinbutton)$/;
  const CONTROLS = 'a[href],button,input:not([type=hidden]),select,textarea,summary,[tabindex]:not([tabindex="-1"])';
  /** Roles that are called by the text inside them. A label replaces that text, so it has to contain it. */
  const BY_TEXT = /^(button|link|tab|option|checkbox|radio|switch|menuitem\w*|treeitem|cell|gridcell|row|columnheader|rowheader|heading)$/;
  /** What stands inside these is not read at all, so nothing important may be in there. */
  const FLAT = /^(img|meter|progressbar)$/;
  const STATE = /^aria-(pressed|checked|selected|expanded|disabled|current|sort)$/;
  /** Which roles can have which state. */
  const CAN = { pressed: /^button$/, checked: /^(checkbox|radio|switch|option|treeitem|menuitem(checkbox|radio))$/, selected: /^(option|tab|row|gridcell|columnheader|rowheader|treeitem)$/, expanded: /^(button|link|combobox|row|tab|menuitem|gridcell|treeitem|listbox|columnheader)$/, sort: /^(columnheader|rowheader)$/, value: /^(slider|spinbutton|progressbar|meter|scrollbar)$/, level: /^(heading|treeitem|listitem|row)$/ };
  const TAG = { button: 'button', summary: 'button', select: 'combobox', textarea: 'textbox', img: 'img', li: 'listitem', ul: 'list', ol: 'list', table: 'table', tr: 'row', td: 'cell', th: 'columnheader', nav: 'navigation', main: 'main', aside: 'complementary', form: 'form', article: 'article', dialog: 'dialog', fieldset: 'group', section: 'region', option: 'option', iframe: 'iframe' };
  const INPUT = { button: 'button', submit: 'button', reset: 'button', image: 'button', checkbox: 'checkbox', radio: 'radio', range: 'slider', number: 'spinbutton', search: 'searchbox' };

  /** For every element we changed: attribute -> what the site had there, and what we put there. */
  const records = new WeakMap();
  const live = new Set();

  /** The site's own value, without ours. */
  function own(el, attr) { const r = records.get(el)?.[attr]; const v = el.getAttribute(attr); return r && v === r.now ? r.was : v; }

  function roleOf(el) {
    const given = own(el, 'role');
    if (given) return given.trim().split(/\s+/)[0];
    const t = el.localName;
    if (t === 'a') return el.hasAttribute('href') ? 'link' : '';
    if (t === 'input') return INPUT[(el.getAttribute('type') || 'text').toLowerCase()] || 'textbox';
    return /^h[1-6]$/.test(t) ? 'heading' : TAG[t] || '';
  }

  function shown(el) {
    for (let e = el; e; e = e.parentElement) { const s = getComputedStyle(e); if (s.display === 'none' || s.opacity === '0' || (e === el && s.visibility !== 'visible')) return false; }
    return true;
  }

  // ------------------------------------------------------------------ templates

  let why = '';
  const miss = (text) => { why ||= text; return ''; };

  /** The last one that comes before this element, for pages without any boxes. */
  const before = (el, sel) => [...D.querySelectorAll(sel)].filter((x) => x.compareDocumentPosition(el) & 4 && !x.contains(el)).pop();

  /**
   * The one thing that belongs to this element: inside it, or else inside the closest box around it that has one.
   * If that is not clear, nothing is taken, because a wrong name is worse than none.
   */
  function near(el, sel, find) {
    const inside = el.querySelectorAll(sel);
    if (inside.length) return inside.length === 1 ? inside[0] : miss(`"${sel}" is there ${inside.length} times inside it`) || null;
    for (let from = el, e = el.parentElement; e; [from, e] = [e, e.parentElement]) {
      const hits = [...e.querySelectorAll(sel)].filter((x) => x !== el);
      if (!hits.length) { if (e.matches(sel)) return e; continue; }
      if (hits.length > 1) return miss(`"${sel}" is there ${hits.length} times in the closest box that has it (${e.localName}${e.className && typeof e.className === 'string' ? `.${e.className.trim().split(/\s+/)[0]}` : ''})`) || null;
      // Does it belong to a neighbour that is meant by the same fix?
      const branch = [...e.children].find((c) => c !== from && c.contains(hits[0]));
      if (branch && find && (branch.matches(find) || branch.querySelector(find))) return miss(`"${sel}" is only there for another one`) || null;
      return hits[0];
    }
    return null;
  }
  const either = (yes, words) => (words ? words[yes ? 0 : 1] : String(Boolean(yes)));

  const PART = {
    text: (el, sel, find) => { const e = sel ? near(el, sel, find) : el; return (e && cut(seen(e), 120)) || miss(sel ? `no text at "${sel}"` : 'it has no text'); },
    value: (el, sel, find) => { const e = sel ? near(el, sel, find) : el; const v = e && (e.localName === 'select' ? e.selectedOptions[0]?.textContent : e.type === 'checkbox' || e.type === 'radio' ? String(e.checked) : e.value); return clean(v) || miss(`no value at "${sel}"`); },
    before: (el, sel) => { const e = before(el, sel); return (e && cut(seen(e), 120)) || miss(`no text at "${sel}" before it`); },
    attr: (el, arg, find) => { const [, name, sel] = /^([\w:-]+)(?:@(.+))?$/.exec(arg) || []; const e = sel ? near(el, sel, find) : el; return clean(e && name ? own(e, name) : '') || miss(`no attribute "${arg}"`); },
    is: (el, sel, find, words) => either(el.matches(sel), words),
    has: (el, sel, find, words) => either(el.querySelector(sel), words),
    shown: (el, sel, find, words) => { const was = why; const e = near(el, sel, find); const no = why; why = was; return no && no !== was ? miss(no) : either(e && shown(e), words); },
    index: (el, sel, find) => String([...el.parentElement.children].filter((c) => c.matches(find)).indexOf(el) + 1),
    count: (el, sel, find) => String([...el.parentElement.children].filter((c) => c.matches(find)).length),
  };

  /** Fills in "Remove {text:h3}". Sets `why` if a part of it is not there. */
  function fill(el, template, find) {
    why = '';
    return clean(template.replace(/\{(\w+)(?::([^{}]*))?\}/g, (_, what, arg = '') => {
      const [, sel, yes, no] = /^(.*?)\?([^?:]*):([^?:]*)$/.exec(arg) || [];
      try { return PART[what] ? PART[what](el, sel ?? arg, find, sel === undefined ? null : [yes, no]) : miss(`there is no {${what}}`); } catch { return miss(`"${sel ?? arg}" is not a CSS selector`); }
    }));
  }

  // ---------------------------------------------------------------------- rules

  /** Says why something must not be set here, or nothing if it may. */
  function wrong(el, attr, value, role) {
    if (attr === 'role') {
      if (el.matches(NATIVE)) return `<${el.localName}> has a role of its own`;
      if (own(el, 'role')) return `the site has already given it the role ${own(el, 'role')}`;
      if (value === 'textbox' && !el.isContentEditable) return 'nothing can be written in it';
      if (FLAT.test(value) && seen(el)) return `as ${value} the text inside it would no longer be read`;
      return (PRESS.test(value) || FLAT.test(value)) && el.querySelector(CONTROLS) ? 'there are other controls inside it' : '';
    }
    const can = CAN[attr.startsWith('aria-value') ? 'value' : attr.slice(5)];
    if (can && !can.test(role)) return `${attr} means nothing on ${role ? `a ${role}` : 'something without a role'}`;
    if (STATE.test(attr)) return /^(true|false|mixed|page|step|location|date|time|ascending|descending|none|other)$/.test(value) ? '' : `"${value}" is not a state`;
    if (attr === 'alt') return el.matches('img,area,input[type=image]') ? '' : `<${el.localName}> takes no alt`;
    if (attr === 'aria-label') {
      if (!/[\p{L}\p{N}]/u.test(value)) return 'the label is empty';
      if (!role) return 'a label on something without a role is not read by anybody';
      const text = BY_TEXT.test(role) ? flat(seen(el)) : '';
      if (text && !` ${flat(value)} `.includes(` ${text} `)) return `people read "${cut(seen(el), 60)}" here, so the label has to contain that`;
    }
    return '';
  }

  // -------------------------------------------------------------------- setting

  /** Sets one attribute, or takes ours away if `now` is nothing. */
  function put(el, attr, now) {
    const all = records.get(el) || {};
    const r = all[attr];
    const value = el.getAttribute(attr);
    if (r?.off) return;
    if (r && value !== r.now) {
      // The page was drawn anew without our value: set it again. The site has its own, newer value: that one counts.
      if (value !== r.was || ++r.times > 50) { r.off = true; return; }
    }
    if (now === undefined) {
      if (!r) return;
      if (r.was === null) el.removeAttribute(attr); else el.setAttribute(attr, r.was);
      delete all[attr];
      return;
    }
    if (value === now) return;
    if (r) r.now = now; else all[attr] = { was: value, now, times: 0 };
    records.set(el, all);
    live.add(el);
    el.setAttribute(attr, now);
  }

  const fits = (page) => {
    if (!page || page === '*') return true;
    const here = location.pathname + (page.includes('?') ? location.search : '') + (page.includes('#') ? location.hash : '');
    return new RegExp(`^${page.replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\/$/, '')}/?$`).test(here);
  };

  /** Brings all labels up to date. With a list, it also writes down what it did, and why not. */
  function apply(report) {
    const want = new Map();
    FIXES.forEach((f, fix) => {
      if (!fits(f.page)) return;
      let hits;
      try { hits = D.querySelectorAll(f.find); } catch { report?.push({ fix, why: `"${f.find}" is not a CSS selector` }); return; }
      for (const el of hits) {
        const set = { ...want.get(el) };
        for (const attr of Object.keys(f.set).sort((a, b) => (b === 'role') - (a === 'role'))) {
          const now = cut(fill(el, f.set[attr], f.find), 160);
          if (attr === 'role' && now === roleOf(el)) continue;
          const no = why || wrong(el, attr, now, set.role || roleOf(el));
          report?.push({ fix, el, attr, was: own(el, attr), now, why: no });
          if (!no) set[attr] = now; else if (attr === 'role') break;
        }
        want.set(el, set);
      }
    });
    // A button inside a button: the inner one is the real one.
    for (const [el, set] of want) if (PRESS.test(set.role)) for (let e = el.parentElement; e; e = e.parentElement) if (PRESS.test(want.get(e)?.role)) { want.set(e, {}); report?.push({ fix: -1, el: e, attr: 'role', was: null, now: '', why: 'the patch puts another control inside it' }); }
    for (const el of live) {
      if (!el.isConnected) { live.delete(el); continue; }
      const set = want.get(el) || {};
      for (const attr of Object.keys(records.get(el))) if (!(attr in set)) put(el, attr);
    }
    for (const [el, set] of want) for (const attr in set) put(el, attr, set[attr]);
  }

  // ------------------------------------------------------------------- watching

  let due = 0;
  let took = 0;
  let last = 0;
  let running = false;
  const watch = new MutationObserver(() => later());
  /** Changes come in bunches. One look a moment later is enough for all of them. A huge page gets a longer break between two looks, but the first look after a calm time never waits. */
  function later() { if (running && !due) due = setTimeout(now, Math.max(20, last + took * 10 - performance.now())); }
  function now() { due = 0; if (!running) return; const t = performance.now(); apply(); watch.takeRecords(); last = performance.now(); took = last - t; }

  function on() {
    if (running) return;
    running = true;
    watch.observe(D, { subtree: true, childList: true, characterData: true, attributes: true });
    now();
  }
  function off() {
    running = false;
    watch.disconnect();
    clearTimeout(due);
    due = 0;
    for (const el of live) for (const attr of Object.keys(records.get(el))) put(el, attr);
    live.clear();
  }
  // What is typed or ticked does not show up as a change of the page.
  for (const type of ['input', 'change', 'click', 'toggle', 'transitionend', 'animationend']) D.addEventListener(type, later, true);
  addEventListener('popstate', later);

  /** For looking behind the curtain: `unsnag.off()` shows the page as it was, `unsnag.list()` what is set right now. */
  Object.defineProperty(window, 'unsnag', { value: {
    on, off, fixes: FIXES,
    list: () => [...live].filter((el) => el.isConnected).flatMap((el) => Object.entries(records.get(el)).filter(([, r]) => !r.off).map(([attr, r]) => ({ el, attr, was: r.was, now: r.now }))),
    check: () => { const report = []; apply(report); watch.takeRecords(); return report; },
  }, configurable: true });
  if (D.readyState === 'loading') D.addEventListener('DOMContentLoaded', now);
  on();
}
