function trim(max, care = []) {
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
