function lines() {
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
