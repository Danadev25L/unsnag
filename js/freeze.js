async function freeze(refs) {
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
