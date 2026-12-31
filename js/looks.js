function looks() {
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
