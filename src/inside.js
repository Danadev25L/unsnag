/**
 * Functions that run INSIDE a page. Their source text is sent to the browser,
 * so none of them may use anything from outside itself.
 */

/**
 * The page as it is right now, as one HTML file: styles included, fields filled in, no scripts, no passwords.
 * With such a file everything can be checked again later, always with the same result.
 * @param {number[]} refs numbers of the controls the visitor saw, to be written into the file
 */
export async function freeze(refs) {
  const D = document;
  const copy = D.documentElement.cloneNode(true);
  const from = [D.documentElement, ...D.documentElement.querySelectorAll('*')];
  const to = [copy, ...copy.querySelectorAll('*')];
  if (from.length > 20000) return '';
  const twin = new Map(from.map((e, i) => [e, to[i]]));
  // What Unsnag has added does not belong to the website.
  for (const { el, attr, was } of window.unsnag?.list() || []) { const c = twin.get(el); if (c) { if (was === null) c.removeAttribute(attr); else c.setAttribute(attr, was); } }
  for (const i of refs) twin.get(window.__pacenote.elementOf(i))?.setAttribute('data-un', i);

  const css = [];
  const known = (window.__unsnagCss ||= {});
  const absolute = (text, base) => text.replace(/url\(\s*(['"]?)(?!data:|https?:|#|\/\/)([^'")]+)\1\s*\)/g, (_, q, u) => `url("${new URL(u, base).href}")`);
  from.forEach((e, i) => {
    const c = to[i];
    const t = e.localName;
    if (t === 'input') { if (/^(checkbox|radio)$/.test(e.type)) c.toggleAttribute('checked', e.checked); else if (e.type === 'password') c.removeAttribute('value'); else if (e.type !== 'file' && e.value !== e.getAttribute('value')) c.setAttribute('value', e.value); } else if (t === 'textarea') c.textContent = e.value; else if (t === 'option') c.toggleAttribute('selected', e.selected);
    if (window.__pacenote.listens(e)) c.setAttribute('data-un-click', '');
    for (const a of [...c.attributes]) if (/^on/i.test(a.name) || a.name === 'autofocus' || a.name === 'autoplay') c.removeAttribute(a.name);
    if (t === 'iframe') c.removeAttribute('src');
  });
  for (const e of D.querySelectorAll('style,link[rel~=stylesheet]')) {
    let text = '';
    const href = e.localName === 'link' ? e.href : '';
    if (href) {
      try { text = known[href] ??= absolute(await (await fetch(href)).text(), href); } catch { css.push(`@import url("${href}");`); continue; }
    } else {
      text = e.textContent;
      // Some frameworks add their rules by script. Then they are not in the text.
      if (!text.trim()) try { text = [...e.sheet.cssRules].map((r) => r.cssText).join('\n'); } catch { /* none */ }
    }
    if (e.sheet?.disabled || !text) continue;
    const media = e.getAttribute('media');
    css.push(media && media !== 'all' ? `@media ${media} {\n${text}\n}` : text);
  }
  for (const s of D.adoptedStyleSheets || []) try { css.push([...s.cssRules].map((r) => r.cssText).join('\n')); } catch { /* none */ }
  for (const e of copy.querySelectorAll('script,style,link,noscript,base,object,embed,meta[http-equiv]')) e.remove();
  const style = D.createElement('style');
  style.textContent = css.sort((a, b) => b.startsWith('@import') - a.startsWith('@import')).join('\n').replace(/<\/style/gi, '<\\/style');
  (copy.querySelector('head') || copy).append(style);
  const html = `<!doctype html>\n${copy.outerHTML}`;
  return html.length > 4e6 ? '' : html;
}

/**
 * The HTML of a frozen page, short enough for an AI: no scripts, no drawings, and of many equal
 * things only the first few. What does not stand in the real HTML is marked with ~.
 * @param {number} max characters
 * @param {(number | string)[]} care what matters most: numbers of controls, or selectors
 */
export function trim(max, care = []) {
  const KEEP = /^(id|class|role|type|name|value|placeholder|href|alt|title|for|checked|disabled|selected|tabindex|hidden|open|style|contenteditable|aria-.*|data-(?!un\b|un-|v-).*)$/;
  const SKIP = /^(script|style|link|meta|template|noscript|head|source|track|defs|br|hr|wbr)$/;
  const VOID = /^(input|img|area|col)$/;
  const short = (s, n) => { const t = String(s).replace(/\s+/g, ' ').trim(); return t.length > n ? `${t.slice(0, n - 1)}…` : t; };
  const shapes = new Map();
  const shape = (el, d = 0) => { const k = /^(input|select|textarea)$/.test(el.localName) ? `${el.localName}.${el.type}.${el.name || el.id || el.placeholder}` : `${el.localName}.${[...el.classList].sort().join('.')}`; return d > 2 ? k : `${k}(${[...el.children].slice(0, 12).map((c) => shape(c, d + 1)).join()})`; };
  const shapeOf = (el) => { let s = shapes.get(el); if (!s) shapes.set(el, s = shape(el)); return s; };
  const matters = new Set();
  const find = (at) => { try { return document.querySelector(typeof at === 'number' ? `[data-un="${at}"]` : at); } catch { return null; } };
  for (const at of care) for (let e = find(at); e; e = e.parentElement) matters.add(e);

  function picture(el) {
    const use = el.querySelector('use');
    const said = el.querySelector('title')?.textContent || use?.getAttribute('href') || use?.getAttribute('xlink:href');
    if (said) return short(said, 60);
    const d = el.querySelector('path')?.getAttribute('d');
    return d ? `path ${short(d, 70)}` : [...el.children].slice(0, 5).map((c) => c.localName).join(' ');
  }

  function write(o) {
    const out = [];
    let size = 0;
    const put = (depth, s) => { size += s.length + depth + 1; out.push(' '.repeat(depth) + s); };
    const go = (el, depth) => {
      if (size > max) return;
      const t = el.localName;
      if (SKIP.test(t)) return;
      const st = getComputedStyle(el);
      const svg = t === 'svg';
      let s = `<${t}`;
      for (const a of el.attributes) {
        if (!KEEP.test(a.name) || (svg && !/^(class|role|aria-.*|id|title)$/.test(a.name)) || (o.few && !/^(id|class|role|type|for|aria-.*|data-(state|value|id|name).*)$/.test(a.name))) continue;
        const v = /^data:/.test(a.value) ? 'data:…' : short(a.value, o.attr);
        s += v || a.value === '' ? ` ${a.name}${v ? `="${v}"` : ''}` : '';
      }
      if (el.hasAttribute('data-un')) s += ` ~ref=${el.getAttribute('data-un')}`;
      if (el.hasAttribute('data-un-click')) s += ' ~click';
      if (svg) s += ` ~picture="${picture(el)}"`;
      else {
        const bg = st.backgroundImage;
        if (bg && bg !== 'none' && !/gradient/.test(bg)) s += ` ~picture="${short(bg.replace(/^url\(["']?|["']?\)$/g, '').split('/').pop(), 60)}"`;
        if (!el.children.length && !el.textContent.trim()) {
          const c = st.backgroundColor;
          if (c && !/^(transparent|rgba\(0, 0, 0, 0\))$/.test(c)) s += ` ~color="${c}"`;
        }
        // Text that only the style sheet writes. People see it, but it is nowhere in the HTML.
        const drawn = window.__pacenote.drawn(el).filter(Boolean).join(' … ');
        if (drawn) s += ` ~draws="${short(drawn, 40)}"`;
      }
      const gone = st.display === 'none';
      if (gone) s += ' ~hidden';
      if (svg || VOID.test(t)) { put(depth, `${s}>`); return; }
      const kids = [...el.childNodes].filter((n) => (n.nodeType === 1 && !SKIP.test(n.localName)) || (n.nodeType === 3 && n.data.trim()));
      if (gone && (el.getElementsByTagName('*').length > 25 || el.textContent.length > 600) && !matters.has(el)) { put(depth, `${s}>…</${t}>`); return; }
      if (!kids.some((n) => n.nodeType === 1)) { put(depth, `${s}>${short(el.textContent, o.text)}</${t}>`); return; }
      put(depth, `${s}>`);
      const count = new Map();
      let left = 0;
      const rest = () => { if (left) put(depth + 1, `<!-- ${left} more like this -->`); left = 0; };
      for (const n of kids) {
        if (n.nodeType === 3) { rest(); put(depth + 1, short(n.data, o.text)); continue; }
        const k = shapeOf(n);
        const c = (count.get(k) || 0) + 1;
        count.set(k, c);
        if (c > o.same) { left++; continue; }
        rest();
        if (o.only && !matters.has(n) && n.getElementsByTagName('*').length > 8) put(depth + 1, `<${n.localName}${n.id ? ` id="${n.id}"` : ''}${n.classList.length ? ` class="${short(n.className, 60)}"` : ''}>…</${n.localName}>`);
        else go(n, depth + 1);
      }
      rest();
      put(depth, `</${t}>`);
    };
    go(document.body, 0);
    return out.join('\n');
  }

  let text = '';
  for (const o of [{ same: 3, text: 100, attr: 90 }, { same: 2, text: 60, attr: 60 }, { same: 2, text: 40, attr: 50, few: true }, { same: 1, text: 30, attr: 40, few: true }, { same: 2, text: 60, attr: 60, only: true }, { same: 1, text: 30, attr: 40, few: true, only: true }]) {
    text = write(o);
    if (text.length <= max) return text;
  }
  return `${text.slice(0, max)}\n<!-- the rest is left out -->`;
}

/** The page as a list of short lines, one for each element, indented by depth. Two such lists show what a click has changed. */
export function lines() {
  const out = [];
  const short = (s, n) => { const t = String(s ?? '').replace(/\s+/g, ' ').trim(); return t.length > n ? `${t.slice(0, n - 1)}…` : t; };
  const go = (el, depth) => {
    const t = el.localName;
    if (/^(script|style|link|meta|template|noscript|br)$/.test(t)) return;
    let s = `${' '.repeat(depth)}<${t}`;
    for (const a of el.attributes) if (/^(id|class|style|href|src|role|type|for|placeholder|disabled|hidden|open|title|alt|aria-.*|data-(?!un\b|un-).*)$/.test(a.name)) s += ` ${a.name}${a.value ? `="${short(a.value, 60)}"` : ''}`;
    if (/^(input|select|textarea)$/.test(t) && el.type !== 'password') s += ` value="${short(el.value, 40)}"${el.checked ? ' checked' : ''}`;
    if (t !== 'svg' && getComputedStyle(el).display === 'none') s += ' ~hidden';
    const own = t === 'svg' ? '' : short([...el.childNodes].filter((n) => n.nodeType === 3).map((n) => n.data).join(' '), 80);
    out.push(`${s}>${own}`);
    if (t !== 'svg') for (const c of el.children) go(c, depth + 1);
  };
  if (document.body) go(document.body, 0);
  return out;
}

/**
 * Everything that can be pressed or filled in, also what only shows up under the mouse, and whether it says what it is.
 * Things that look the same (same tag, same class, same picture) get the same `kind`. `mark` is a class that looks like
 * a state, such as "active", on something that does not say in which state it is.
 * @param {object[]} all the controls of a plain reading, see `things` in view.js
 */
export function controls(all) {
  const P = window.__pacenote;
  const MARK = /^(is[-_]|has[-_])?(on|active|selected|open|opened|checked|current|pressed|expanded|toggled)$|(--|__|[-_])(active|selected|checked|current|pressed|expanded)$/i;
  const markOf = (el) => {
    if (el.matches('input,select,textarea,option,summary,[aria-pressed],[aria-checked],[aria-selected],[aria-expanded],[aria-current]')) return '';
    // In menus it is often the list item around the link that has the class.
    const around = el.parentElement?.localName === 'li' && el.parentElement.children.length === 1 ? [...el.parentElement.classList] : [];
    return [...el.classList, ...around].find((c) => MARK.test(c)) || '';
  };
  const short = (s, n) => { const t = String(s ?? '').replace(/\s+/g, ' ').trim(); return t.length > n ? `${t.slice(0, n - 1)}…` : t; };
  /** The HTML of an element. A password that the website itself writes into a field is left out. */
  const code = (el) => {
    if (![el, ...el.querySelectorAll('input')].some((e) => e.type === 'password')) return el.outerHTML;
    const c = el.cloneNode(true);
    for (const e of [c, ...c.querySelectorAll('input')]) if (e.type === 'password') e.removeAttribute('value');
    return c.outerHTML;
  };
  const out = [];
  const known = new Set(all.map((n) => n.i));
  for (const [i, by] of P.hoverOnly()) if (!known.has(i)) { const { role, name } = P.fingerprint(i); all.push({ i, r: role, n: name, by }); }
  for (const n of all) {
    const el = P.elementOf(n.i);
    if (!el) continue;
    const { css, row, section } = P.fingerprint(n.i);
    const pic = el.localName === 'svg' ? el : el.querySelector('svg');
    const drawn = pic ? short(pic.innerHTML, 80) : '';
    const name = short(n.n, 80);
    out.push({
      css, role: n.r, name, section, by: n.by ? P.fingerprint(n.by).css : '', over: n.by ? row || short(P.elementOf(n.by).textContent, 80) || 'the box around it' : '', states: n.s || [], ref: Number(el.getAttribute('data-un')) || 0,
      kind: `${el.localName}.${[...el.classList].filter((c) => !/^(on|active|selected|open|checked|current|is-.*|has-.*)$/.test(c)).sort().join('.')}|${drawn}|${/^(input|select|textarea)$/.test(el.localName) ? el.type + (el.name || el.id || el.placeholder) : ''}`,
      bare: Boolean(n.bare), clear: n.r !== 'clickable' && !n.bare && /\p{L}{2}/u.test(name), mark: markOf(el),
      html: short(code(el).replace(/(<svg\b[^>]*>)[\s\S]*?<\/svg>/g, '$1').replace(/ (?:data-un[\w-]*|viewBox|width|height|fill|stroke[\w-]*|xmlns[\w:]*)="[^"]*"/g, ''), 200),
    });
  }
  return out;
}

/** What the patch does on this page, and what it could not do, fix by fix. */
export function audit() {
  const P = window.__pacenote;
  const short = (s, n) => { const t = String(s ?? '').replace(/\s+/g, ' ').trim(); return t.length > n ? `${t.slice(0, n - 1)}…` : t; };
  const all = new Map();
  // Without a single fix that may be tried there is nothing of ours in the page.
  const checks = window.unsnag?.check() || [];
  const ours = new Map();
  for (const { el, attr, was } of window.unsnag?.list() || []) ours.set(el, [...(ours.get(el) || []), [attr, was]]);
  /** The element as the website made it. */
  const html = (el) => {
    const c = el.cloneNode(true);
    const [from, to] = [[el, ...el.querySelectorAll('*')], [c, ...c.querySelectorAll('*')]];
    from.forEach((e, i) => { for (const [attr, was] of ours.get(e) || []) if (was === null) to[i].removeAttribute(attr); else to[i].setAttribute(attr, was); });
    for (const e of to) if (e.type === 'password') e.removeAttribute('value');
    return short(c.outerHTML.replace(/(<svg\b[^>]*>)[\s\S]*?<\/svg>/g, '$1').replace(/ (?:data-un[\w-]*|viewBox|width|height|fill|stroke[\w-]*|xmlns[\w:]*)="[^"]*"/g, ''), 200);
  };
  for (const { fix, el, attr, now, why } of checks) {
    const f = all.get(fix) || { fix, els: new Map(), wrong: [], values: {} };
    all.set(fix, f);
    if (!el) { f.wrong.push({ attr: '', now: '', why, html: '' }); continue; }
    if (!f.els.has(el)) f.els.set(el, {});
    // Many pages keep an empty copy of everything out of sight, to make new ones from it. What is wrong there matters to nobody.
    if (why) { const hid = !el.getClientRects().length; if (f.wrong.length < 6 && !f.wrong.some((w) => w.why === why && w.hid === hid)) f.wrong.push({ attr, now, why, hid, html: html(el) }); } else { f.els.get(el)[attr] = now; const v = (f.values[attr] ||= []); if (v.length < 8 && !v.includes(now)) v.push(now); }
  }
  // Two fixes for the same thing: the later one counts.
  const last = new Map();
  for (const { fix, el, attr, why } of checks) if (el && !why) last.set(el, { ...last.get(el), [attr]: fix });
  return [...all.values()].map(({ fix, els, wrong, values }) => {
    const got = [...els].filter(([, set]) => Object.keys(set).length);
    // Different things with one and the same name are as good as without a name.
    const names = new Map();
    for (const [el, set] of got) if (set['aria-label']) names.set(set['aria-label'], [...(names.get(set['aria-label']) || []), el]);
    const [twin, many] = [...names].sort((a, b) => b[1].length - a[1].length)[0] || ['', []];
    return { fix, hits: els.size, wins: got.filter(([el, set]) => Object.keys(set).some((a) => last.get(el)[a] === fix)).length, wrong, values, twins: many.length > 1 ? { name: twin, count: many.length, html: many.slice(0, 2).map(html) } : null, got: got.slice(0, 40).map(([el, set]) => { const { css, row, section } = P.fingerprint(P.number(el)); return { css, near: short(row || section, 80), html: html(el), set }; }) };
  });
}

/** What people read on the page, and nothing else. */
export function readable() {
  return String(document.body?.innerText ?? '').replace(/[ \t\u00a0]+/g, ' ').replace(/\s*\n\s*/g, '\n').trim();
}

/** Everything a person could notice: texts, boxes and all styles. Two pages that look alike give the same list. */
export function looks() {
  const out = [];
  for (const e of document.body.querySelectorAll('*')) {
    const s = getComputedStyle(e);
    const r = e.getBoundingClientRect();
    let css = '';
    for (let i = 0; i < s.length; i++) css += `${s[i]}:${s.getPropertyValue(s[i])};`;
    out.push(`${e.localName}|${[r.x, r.y, r.width, r.height].map(Math.round)}|${css || `${s.display},${s.color},${s.backgroundColor},${s.visibility},${s.opacity},${s.cursor},${s.fontWeight},${s.border},${s.margin},${s.padding}`}|${[...e.childNodes].filter((n) => n.nodeType === 3).map((n) => n.data).join('|')}`);
  }
  return out;
}

/**
 * Style rules that look at names, roles or states, and that hit something else with the fixes than without.
 * Many websites show the hidden name of a button as a small text under the mouse. Then people would notice a fix.
 */
export function styled() {
  const rules = [];
  const walk = (list) => { for (const r of list) { if (r.selectorText) { if (/\[(role|alt|aria-)/.test(r.selectorText) || /attr\(\s*(role|alt|aria-)/.test(r.cssText)) rules.push([r.selectorText, r.cssText]); } if (r.cssRules) walk(r.cssRules); } };
  for (const s of document.styleSheets) try { walk(s.cssRules); } catch { /* not readable */ }
  if (!rules.length) return [];
  // Whatever only happens under the mouse counts as if it was there now.
  const still = (sel) => sel.replace(/::?(before|after|first-line|first-letter|marker|placeholder|selection)\b|:(hover|focus-visible|focus-within|focus|active)\b/g, '').replace(/(^|[\s>+~,(])(?=[\s>+~,)]|$)/g, '$1*');
  const hits = (sel) => { try { return [...document.querySelectorAll(still(sel))]; } catch { return []; } };
  const set = new Map();
  for (const { el, attr } of window.unsnag.list()) set.set(el, [...(set.get(el) || []), attr]);
  const on = rules.map(([sel]) => hits(sel));
  window.unsnag.off();
  const off = rules.map(([sel]) => hits(sel));
  window.unsnag.on();
  return rules.filter(([, css], k) => on[k].length !== off[k].length || on[k].some((e, i) => e !== off[k][i]) || on[k].some((e) => set.get(e)?.some((a) => new RegExp(`attr\\(\\s*${a}\\b`).test(css)))).map(([sel]) => `the style rule "${sel.slice(0, 120)}" reacts to it`);
}
