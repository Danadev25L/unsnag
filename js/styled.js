function styled() {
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
