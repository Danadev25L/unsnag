function audit() {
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
