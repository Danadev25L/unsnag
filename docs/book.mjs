/**
 * Sets the pages of docs/ as one book, for docs/unsnag.pdf. Chrome sets the type and breaks the pages.
 *
 * It cannot count pages into a list of contents. So the book is printed twice: the first time only to see
 * on which page every heading stands.
 */
import { readFileSync } from 'node:fs';
import { cover, LOOK, onPaper, sequence } from './pictures.mjs';

const here = (name) => new URL(name, import.meta.url);
const CHAPTERS = ['architecture', 'decisions', 'fixes', 'config', 'cli', 'api'];
const esc = (s) => s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);
/** The name GitHub gives to a heading, so that links between the pages work in both places. */
export const slug = (s) => s.replace(/`/g, '').toLowerCase().replace(/[^\p{L}\p{N}\s_-]/gu, '').replace(/\s/g, '-');

/** Code in a line. A short name stays in one piece. A long one may break after a dot, a slash or an equals sign, but not at a hyphen. */
const code = (c) => (c.length < 25 ? `<code class="one">${esc(c)}</code>` : `<code>${esc(c).replace(/[\w-]*-[\w-]*|[/.=|](?=\w)/g, (m) => (m.includes('-') ? `<span>${m}</span>` : `${m}<wbr>`))}</code>`);

/** Words in one line: code, bold and links. `from` is the page they are on. */
function inline(text, from) {
  const all = [];
  return esc(text.replace(/<!--[\s\S]*?-->/g, '').replace(/`([^`]+)`/g, (_, c) => `\u0001${all.push(c) - 1}\u0001`))
    .replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, words, to) => {
      const [, file, part] = /^([^#]*)#?(.*)$/.exec(to), name = file ? file.replace(/\.md$/, '') : from;
      if (/^https?:/.test(to)) return `<a href="${to}">${words}</a>`;
      return CHAPTERS.includes(name) ? `<a href="#${name}${part ? `--${part}` : ''}">${words}</a>` : words;
    })
    .replace(/\*\*(.+?)\*\*/g, '<b>$1</b>')
    .replace(/\u0001(\d+)\u0001/g, (_, i) => code(all[i]));
}

/** A block of code. A line that is too long goes on a little further in. */
const block = (text) => `<pre>${text.split('\n').map((l) => { const n = /^ */.exec(l)[0].length + 4; return `<span style="padding-left:${n}ch;text-indent:-${n}ch">${esc(l) || ' '}</span>`; }).join('')}</pre>`;

/** The width of a first column with nothing but code in it. Chrome would make it as wide as all names of a cell in one line. */
function column(cells) {
  if (!cells.length || !cells.every((c) => /^(`[^`]+`(, )?)+$/.test(c))) return '';
  const wide = Math.max(...cells.flatMap((c) => { const lines = [0]; for (const [, name, more] of c.matchAll(/`([^`]+)`(,?)/g)) { const n = Math.min(25, name.length + more.length); if (lines.at(-1) && lines.at(-1) + 1 + n > 20) lines.push(n); else lines.push(lines.pop() + (lines.at(-1) ? 1 : 0) + n); } return lines; }));
  return ` style="width:${Math.round(wide * 17.4) / 10 + 5}mm"`;
}

const cells = (line) => line.trim().replace(/^\||\|$/g, '').split(/(?<!\\)\|/).map((c) => c.trim());

/** The Markdown these pages use, as HTML. */
function chapter(name, heads) {
  const text = readFileSync(here(`${name}.md`), 'utf8').replace(/<!-- .*? -->\n/g, '');
  let out = '';
  for (let rest = text; rest.trim();) {
    rest = rest.replace(/^\s*\n/, '');
    const take = (re) => { const m = re.exec(rest); if (m) rest = rest.slice(m[0].length); return m; };
    let m;
    if ((m = take(/^```(\w*)\n([\s\S]*?)\n```\n?/))) out += m[1] === 'mermaid' ? `<figure>${sequence(LOOK.light, m[2])}</figure>` : block(m[2]);
    else if ((m = take(/^(#{1,3}) (.+)\n?/))) {
      const level = m[1].length, id = level === 1 ? name : `${name}--${slug(m[2])}`;
      if (level < 3) heads.push({ level, id, words: inline(m[2], name) });
      out += `<h${level} id="${id}">${inline(m[2], name)}</h${level}>`;
    } else if ((m = take(/^<picture>[\s\S]*?src="([^"]+)">\n<\/picture>\n?/))) out += `<figure>${readFileSync(here(m[1]), 'utf8')}</figure>`;
    else if ((m = take(/^(?:\|.*\n?)+/))) {
      const [head, , ...rows] = m[0].trim().split('\n').map(cells), wide = head.length, part = (r) => wide > 1 && r[0] && r.slice(1).every((c) => !c) && /^\*\*/.test(r[0]);
      // A row with only its first cell filled is a small heading inside the table.
      const first = column(rows.filter((r) => !part(r)).map((r) => r[0]));
      // A page never begins or ends with fewer than three rows of a table.
      const hold = (i) => (i < 2 ? ' class="down"' : i > rows.length - 3 ? ' class="up"' : '');
      const row = (r, i) => (part(r) ? `<tr class="part"><td colspan="${wide}">${inline(r[0], name)}</td></tr>` : `<tr${hold(i)}>${r.map((c, i) => `<td${i ? '' : first}>${inline(c, name)}</td>`).join('')}</tr>`);
      out += `<table>${head.some(Boolean) ? `<thead><tr>${head.map((c) => `<th>${inline(c, name)}</th>`).join('')}</tr></thead>` : ''}<tbody>${rows.map(row).join('')}</tbody></table>`;
    } else if ((m = take(/^(?:- .*\n?)+/))) out += `<ul>${m[0].trim().split('\n').map((l) => `<li>${inline(l.slice(2), name)}</li>`).join('')}</ul>`;
    else if ((m = take(/^(?:\d+\. .*\n?)+/))) out += `<ol>${m[0].trim().split('\n').map((l) => `<li>${inline(l.replace(/^\d+\. /, ''), name)}</li>`).join('')}</ol>`;
    else { m = take(/^.+\n?/); out += `<p${/:$|^\*\*[^*]+\*\*$/.test(m[0].trim()) ? ' class="lead"' : ''}>${inline(m[0].trim(), name)}</p>`; }
  }
  return `<main class="${name}">${out}</main>`;
}

const FACES = [['Alegreya Sans', 400, 'AlegreyaSans-Regular'], ['Alegreya Sans', 700, 'AlegreyaSans-Bold'], ['Alegreya Sans', 800, 'AlegreyaSans-ExtraBold'], ['Fira Mono', 400, 'FiraMono-Regular'], ['Fira Mono', 700, 'FiraMono-Medium']];
const c = LOOK.light;
const style = (titles) => `
${FACES.map(([family, weight, file]) => `@font-face { font-family: "${family}"; font-weight: ${weight}; src: url(data:font/woff2;base64,${readFileSync(here(`fonts/${file}.woff2`)).toString('base64')}) }`).join('\n')}
@page { size: A4; margin: 20mm 22mm 22mm 26mm; @bottom-right { content: counter(page); font: 700 10pt "Alegreya Sans"; color: ${c.ink}; padding-top: 5mm } @bottom-left { font: 10pt "Alegreya Sans"; color: ${c.soft}; padding-top: 5mm } }
@page cover { margin: 0; @bottom-right { content: none } }
${titles.map(([name, words]) => `@page ${name} { @bottom-left { content: "${words}" } }\n.${name} { page: ${name} }`).join('\n')}
* { box-sizing: border-box }
body { margin: 0; color: ${c.ink}; font: 11pt/1.46 "Alegreya Sans"; font-variant-numeric: lining-nums; word-spacing: .045em; -webkit-print-color-adjust: exact }
.cover { page: cover; height: 297mm; overflow: hidden } .cover svg { display: block; width: 210mm; height: 297mm }
main, nav { break-before: page }
h1 { font-size: 31pt; line-height: 1.05; font-weight: 800; margin: 0 0 8mm; padding-bottom: 5mm; background: repeating-linear-gradient(90deg, ${c.after} 0 3.4mm, #0000 3.4mm 5.2mm) 0 100% / 100% .55mm no-repeat }
h2 { font-size: 17.5pt; line-height: 1.15; font-weight: 800; margin: 8.4mm 0 2.4mm } h3 { font-size: 12.5pt; line-height: 1.25; font-weight: 800; margin: 6mm 0 1.4mm }
h1, h2, h3 { break-after: avoid; text-wrap: balance } .lead { break-after: avoid }
p, ul, ol { margin: 0 0 3mm; max-width: 142mm; orphans: 3; widows: 3; text-wrap: pretty }
ul, ol { padding-left: 5.5mm } li { margin: 0 0 1.3mm; padding-left: .8mm } li:first-child { break-after: avoid } li:last-child { break-before: avoid } li::marker { color: ${c.after}; font-weight: 700 }
a { color: inherit; text-decoration: underline ${c.after} .3mm; text-underline-offset: .7mm }
code, pre { font-family: "Fira Mono"; font-size: .82em; word-spacing: 0 } code { overflow-wrap: anywhere; word-spacing: -.08em } .one, code span { white-space: nowrap } h2 code, h3 code { font-size: .86em }
pre { margin: 1mm 0 4.5mm; padding: 3mm 4mm; background: #edf2f9; font-size: 8.4pt; line-height: 1.5; white-space: pre-wrap; overflow-wrap: anywhere; break-inside: avoid } pre span { display: block }
table { width: 100%; border-collapse: collapse; margin: 1mm 0 5mm; font-size: 10pt; line-height: 1.36 }
th, td { text-align: left; vertical-align: top; padding: 1.5mm 4mm 1.5mm 0; border-top: .3mm dashed ${c.seam} } tr > :last-child { padding-right: 0 }
thead th { border: 0; font-weight: 800; padding-bottom: 1mm } thead, tr { break-inside: avoid } thead, .down { break-after: avoid } .up { break-before: avoid }
.part td { padding-top: 3.4mm; border-top: 0; break-after: avoid } .part { break-after: avoid }
figure { margin: 2mm 0 5mm; break-inside: avoid } figure svg { display: block; width: 100%; height: auto }
nav > div { columns: 2; column-gap: 12mm } nav section { break-inside: avoid; margin: 0 0 5mm }
nav a { display: flex; align-items: baseline; text-decoration: none; font-size: 10.5pt; line-height: 1.5 } nav a span { max-width: 62mm } nav a i { flex: 1; border-bottom: .3mm dashed ${c.seam}; margin: 0 1.6mm } nav a b { font-weight: 400 }
nav a:first-child, nav a:first-child b { font-weight: 800; font-size: 12pt }`;

/** On which page of the PDF every link target stands. */
function pagesOf(pdf) {
  const text = pdf.toString('latin1'), order = new Map();
  const object = (id) => text.slice(text.search(new RegExp(`(^|\\n)${id} 0 obj`))).split('endobj', 1)[0];
  const walk = (id) => { const kids = /\/Kids \[([^\]]*)\]/.exec(object(id)); if (kids) for (const [, kid] of kids[1].matchAll(/(\d+) 0 R/g)) walk(kid); else order.set(id, order.size + 1); };
  walk(/\/Pages (\d+) 0 R/.exec(text)[1]);
  return { count: order.size, at: Object.fromEntries([...text.matchAll(/\/([\w.%-]+) \[(\d+) 0 R \/XYZ/g)].map(([, name, id]) => [name, order.get(id)])) };
}

/**
 * @param {{version: string, date: string}} about what the cover says
 * @param {(html: string) => Promise<Buffer>} print makes a PDF of an HTML page
 * @returns {Promise<{pdf: Buffer, pages: number}>}
 */
export async function book(about, print) {
  const heads = [], body = CHAPTERS.map((name) => chapter(name, heads)).join('');
  const titles = heads.filter((h) => h.level === 1).map((h) => [h.id, h.words]);
  const html = (at) => {
    const row = (h) => `<a href="#${h.id}"><span>${h.words}</span><i></i><b>${at[h.id] ?? '00'}</b></a>`;
    const list = titles.map(([name]) => `<section>${heads.filter((h) => h.id === name || h.id.startsWith(`${name}--`)).map(row).join('')}</section>`).join('');
    // The pictures share names inside, such as "twill". So every one gets its own.
    let n = 0;
    return `<!doctype html><html lang="en"><meta charset="utf-8"><title>Unsnag, the engineering docs</title><style>${style(titles)}</style><div class="cover">${cover(LOOK.dark, about)}</div><nav><h1>Contents</h1><div>${list}</div></nav>${body}</html>`
      .replace(/<svg [\s\S]*?<\/svg>/g, (svg) => { n++; return onPaper(svg).replace(/ id="([^"]+)"/g, ` id="p${n}-$1"`).replace(/href="#([^"]+)"/g, `href="#p${n}-$1"`).replace(/url\(#([^)]+)\)/g, `url(#p${n}-$1)`); });
  };
  const first = pagesOf(await print(html({})));
  const pdf = await print(html(first.at)), last = pagesOf(pdf);
  if (heads.some((h) => last.at[h.id] !== first.at[h.id])) throw new Error('The pages moved while the contents were filled in');
  return { pdf, pages: last.count };
}
