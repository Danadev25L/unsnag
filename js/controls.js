function controls(all) {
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
