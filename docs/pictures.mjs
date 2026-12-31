/**
 * Draws the pictures in docs/img: everything is cloth and thread. Blue is a website as it was, a thread
 * that gets caught. Orange is the website with the fixes.
 *
 * An SVG on GitHub may not load a font. So every text is drawn as outlines, from docs/letters.json.
 */
import { readFileSync } from 'node:fs';

const LETTERS = JSON.parse(readFileSync(new URL('letters.json', import.meta.url), 'utf8'));

/** The colours of the report (src/report.js), and what cloth and thread need on top of them. */
export const LOOK = {
  light: {
    cloth: '#c8d5e7', patch: '#dae4f1', seam: '#9db1cd', ink: '#14203a', soft: '#3f5170', before: '#2c4d8c', after: '#a34400', bad: '#a01c2c',
    warp: '#a9bbd6', weft: '#eef3fa', shade: '#6f86aa', chalk: '#4a69a3', fringe: ['#9fb4d3', '#c8d5e7', '#7f97bd', '#eef3fa'],
    blue: ['#1b3465', '#2c4d8c', '#7f9ed8'], orange: ['#6b2a00', '#bd5206', '#ffb06a'], bars: [['#1f3a70', '#33579e', '#8fabe0'], ['#6b2a00', '#bd5206', '#ffb06a']], tape: '#f6d32d', tick: '#17231f',
  },
  dark: {
    cloth: '#16213a', patch: '#1f2d4d', seam: '#3a4c74', ink: '#e6ecf7', soft: '#a9b8d4', before: '#a9bde4', after: '#f4a53f', bad: '#ff9d94',
    warp: '#0f182c', weft: '#3d5079', shade: '#070c18', chalk: '#b9c9e8', fringe: ['#2b3c62', '#16213a', '#51679a', '#8ea3cb'],
    blue: ['#51679a', '#a9bde4', '#e9f0ff'], orange: ['#8f5207', '#f4a53f', '#ffdd9e'], bars: [['#3b5590', '#7a9be0', '#cfdfff'], ['#7d4705', '#d98620', '#ffcf85']], tape: '#f6d32d', tick: '#17231f',
  },
};

// ------------------------------------------------------------------- small tools

/** Chance that is the same every time, so that a picture only changes when something in it changes. */
const dice = (seed) => () => { seed = (seed + 0x6d2b79f5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
const r1 = (n) => String(Math.round(n * 10) / 10).replace(/^(-?)0\./, '$1.');
const r2 = (n) => String(Math.round(n * 100) / 100).replace(/^(-?)0\./, '$1.');
const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]);

/** Every pair of numbers of a path (M, L, C) sent through f. */
const bend = (d, f) => d.replace(/(-?[\d.]+)[ ,]+(-?[\d.]+)/g, (_, x, y) => f(Number(x), Number(y)).map(r1).join(' '));

/** A path (M, L, C) as points at equal distance, each with its direction in degrees. */
function walk(d, step) {
  const raw = [];
  let at = [0, 0];
  for (const [, cmd, body] of d.matchAll(/([MLC])([^MLC]*)/g)) {
    const n = (body.match(/-?\d*\.?\d+/g) || []).map(Number);
    if (cmd !== 'C') for (let i = 0; i < n.length; i += 2) { at = [n[i], n[i + 1]]; raw.push(at); } else {
      for (let i = 0; i < n.length; i += 6) {
        const [a, b, c, e] = [at, [n[i], n[i + 1]], [n[i + 2], n[i + 3]], [n[i + 4], n[i + 5]]];
        for (let k = 1; k <= 60; k++) { const t = k / 60, u = 1 - t; raw.push([0, 1].map((q) => u * u * u * a[q] + 3 * u * u * t * b[q] + 3 * u * t * t * c[q] + t * t * t * e[q])); }
        at = e;
      }
    }
  }
  const far = [0];
  for (let i = 1; i < raw.length; i++) far.push(far[i - 1] + Math.hypot(raw[i][0] - raw[i - 1][0], raw[i][1] - raw[i - 1][1]));
  const long = far.at(-1), count = Math.max(1, Math.round(long / step)), out = [];
  for (let k = 0, i = 1; k <= count; k++) {
    const want = (long * k) / count;
    while (i < raw.length - 1 && far[i] < want) i++;
    const t = (want - far[i - 1]) / (far[i] - far[i - 1] || 1), [p, q] = [raw[i - 1], raw[i]];
    out.push({ x: p[0] + (q[0] - p[0]) * t, y: p[1] + (q[1] - p[1]) * t, a: (Math.atan2(q[1] - p[1], q[0] - p[0]) * 180) / Math.PI });
  }
  return out;
}

/** A soft line through points. */
function through(p) {
  let d = `M${r1(p[0][0])} ${r1(p[0][1])}`;
  for (let i = 0; i < p.length - 1; i++) {
    const [a, b, c, e] = [p[i - 1] || p[i], p[i], p[i + 1], p[i + 2] || p[i + 1]];
    d += `C${[b[0] + (c[0] - a[0]) / 6, b[1] + (c[1] - a[1]) / 6, c[0] - (e[0] - b[0]) / 6, c[1] - (e[1] - b[1]) / 6, c[0], c[1]].map(r1).join(' ')}`;
  }
  return d;
}

// ------------------------------------------------------------------- letters

/** One picture: collects the letters it uses, so that each outline is in the file only once. */
class Sheet {
  used = new Map();

  wide(s, size, face = 'text') {
    const { glyphs, kern } = LETTERS[face];
    let x = 0;
    for (let i = 0; i < s.length; i++) x += (glyphs[s[i]]?.[0] ?? 500) + (kern[s[i]]?.[s[i + 1]] || 0);
    return (x * size) / 1000;
  }

  /** A line of text as outlines. `at` says what x is: start, middle or end. */
  text(x, y, size, s, { face = 'text', fill = 'currentColor', at = 'start', more = '' } = {}) {
    const { glyphs, kern } = LETTERS[face];
    const from = x - (at === 'middle' ? this.wide(s, size, face) / 2 : at === 'end' ? this.wide(s, size, face) : 0);
    let pen = 0, out = '';
    for (let i = 0; i < s.length; i++) {
      const g = glyphs[s[i]];
      if (!g) throw new Error(`No outline for "${s[i]}" in letters.json`);
      if (g[1]) { const id = `${face[0]}${s.charCodeAt(i).toString(36)}`; this.used.set(id, g[1]); out += `<use href="#${id}"${pen ? ` x="${pen}"` : ''}/>`; }
      pen += g[0] + (kern[s[i]]?.[s[i + 1]] || 0);
    }
    return `<g fill="${fill}" transform="translate(${r1(from)} ${r1(y)})scale(${size / 1000} -${size / 1000})"${more}>${out}</g>`;
  }

  /** Words set into lines that are at most `max` wide. */
  lines(s, size, max, face) {
    const out = [''];
    for (const w of s.split(' ')) { const next = out.at(-1) ? `${out.at(-1)} ${w}` : w; if (this.wide(next, size, face) > max && out.at(-1)) out.push(w); else out[out.length - 1] = next; }
    return out;
  }

  /** As many lines as needed, and all about equally long. */
  even(s, size, max, face) {
    const n = this.lines(s, size, max, face).length;
    let wide = max;
    while (wide > size && this.lines(s, size, wide - 6, face).length === n) wide -= 6;
    return this.lines(s, size, wide, face);
  }

  get defs() { return [...this.used].map(([id, d]) => `<path id="${id}" d="${d}"/>`).join(''); }
}

const page = (w, h, about, defs, body, style = '') => `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" role="img" aria-label="${esc(about)}"><title>${esc(about)}</title>${style ? `<style>${style}</style>` : ''}<defs>${defs}</defs>${body}</svg>\n`;

// ------------------------------------------------------------------- cloth and thread

/** A cut piece of denim, `w` x `h`, with loose threads along its edges. Gives {defs, body}. */
function cloth(c, w, h, { seed = 7, edge = 9 } = {}) {
  const d = dice(seed), by = (a, b) => a + (b - a) * d();
  let twill = '', flecks = '', slubs = '';
  for (let x = 0; x < 236; x += by(5.2, 7.4)) twill += `<path d="M${r1(x)} 0v420" stroke-width="${r1(by(2, 3.6))}" stroke-dasharray="${r1(by(10, 13))} ${r1(by(1.2, 2.6))}" stroke-dashoffset="${r1(by(0, 12))}" opacity="${r2(by(0.35, 0.95))}"/>`;
  for (let i = 0; i < 150; i++) flecks += `M${r1(by(4, 330))} ${r1(by(4, 280))}l${r1(by(1.6, 5))} ${r1(by(-1.4, 0.4))}`;
  for (let x = by(0, 20); x < w; x += by(12, 60)) slubs += `<path d="M${r1(x)} 0v${h}" stroke="${d() < 0.5 ? c.weft : c.shade}" stroke-width="${r1(by(1.5, 9))}" opacity="${r2(by(0.03, 0.09))}"/>`;
  // The loose threads of a cut edge: short, uneven, some of them gone.
  const fringe = c.fringe.map(() => '');
  const side = (long, put) => { for (let t = by(1, 4); t < long; t += by(1.8, 4.6)) if (d() < 0.93) { const l = by(edge * 0.35, edge * 1.25), s = by(-1.6, 1.6); fringe[Math.floor(d() * fringe.length)] += put(t, l, s); } };
  const e = edge;
  side(w - 2 * e, (t, l, s) => `M${r1(e + t)} ${r1(e + 2)}l${r1(s)} ${r1(-l - 2)}`);
  side(w - 2 * e, (t, l, s) => `M${r1(e + t)} ${r1(h - e - 2)}l${r1(s)} ${r1(l + 2)}`);
  side(h - 2 * e, (t, l, s) => `M${r1(e + 2)} ${r1(e + t)}l${r1(-l - 2)} ${r1(s)}`);
  side(h - 2 * e, (t, l, s) => `M${r1(w - e - 2)} ${r1(e + t)}l${r1(l + 2)} ${r1(s)}`);
  return {
    defs: `<pattern id="twill" width="236" height="420" patternUnits="userSpaceOnUse" patternTransform="rotate(28)" stroke="${c.warp}">${twill}</pattern><pattern id="flecks" width="334" height="284" patternUnits="userSpaceOnUse"><path d="${flecks}" stroke="${c.weft}" stroke-width="1.5" stroke-linecap="round"/></pattern>`,
    body: `${fringe.map((p, i) => `<path d="${p}" stroke="${c.fringe[i]}" stroke-width="1.7" stroke-linecap="round" fill="none"/>`).join('')}<g fill="none"><path d="M${e} ${e}H${w - e}V${h - e}H${e}z" fill="${c.cloth}"/><path d="M${e} ${e}H${w - e}V${h - e}H${e}z" fill="url(#twill)" opacity=".55"/><path d="M${e} ${e}H${w - e}V${h - e}H${e}z" fill="url(#flecks)" opacity=".5"/>${slubs}</g>`,
  };
}

/** The links of a chain stitch, one drawing for each of 12 directions, because the light always comes from the top left. */
function links(ply, name) {
  let out = '';
  const loop = 'M-3 0C1 -8.500 14 -9.500 18.500 -4.500C21.500 -1.500 21.500 1.500 18.500 4.500C14 9.500 1 8.500 -3 0';
  for (let k = 0; k < 12; k++) {
    const a = (-k * 30 * Math.PI) / 180, lx = r1(-1.5 * Math.cos(a) + 1.5 * Math.sin(a)), ly = r1(-1.5 * Math.sin(a) - 1.5 * Math.cos(a));
    out += `<g id="link-${name}${k}" fill="none" stroke-linecap="round"><path d="${loop}" stroke="${ply[0]}" stroke-width="8.400"/><path d="${loop}" stroke="${ply[1]}" stroke-width="6.200"/><path d="${loop}" stroke="${ply[2]}" stroke-width="1.700" stroke-dasharray="3.400 2.600" transform="translate(${lx} ${ly})"/></g>`;
  }
  return out;
}

/** A line sewn in chain stitch. Gives the links and the line they really follow. `more(i)` adds attributes to link number i. */
function chain(d, name, rnd, { pitch = 16.5, more = () => '' } = {}) {
  const p = walk(d, pitch);
  const body = p.slice(0, -1).map((q, i) => {
    const n = p[i + 1], a = (Math.atan2(n.y - q.y, n.x - q.x) * 180) / Math.PI + (rnd() - 0.5) * 7;
    const k = Math.round((((a % 360) + 360) % 360) / 30) % 12;
    return `<use href="#link-${name}${k}" transform="translate(${r1(q.x + rnd() - 0.5)} ${r1(q.y + rnd() - 0.5)})rotate(${Math.round(a)})"${more(i)}/>`;
  }).join('');
  return { body, count: p.length - 1, line: `M${p.map((q) => `${r1(q.x)} ${r1(q.y)}`).join('L')}` };
}

/** A loose thread of two strands. Drawn piece by piece, so that it lies over itself where it crosses. */
function yarn(d, ply, { size = 6.6, casing = ply[0], piece = 22 } = {}) {
  const p = walk(d, 2);
  let out = '';
  const every = Math.round(piece / 2);
  for (let i = 0; i < p.length - 1; i += every) {
    const part = p.slice(i, i + every + 1);
    const line = `M${part.filter((_, k) => k % 3 === 0 || k === part.length - 1).map((q) => `${r1(q.x)} ${r1(q.y)}`).join('L')}`;
    let twist = '';
    for (let k = 1; k < part.length; k += 3) { const q = part[k], a = ((q.a - 42) * Math.PI) / 180, s = size * 0.42; twist += `M${r1(q.x - Math.cos(a) * s)} ${r1(q.y - Math.sin(a) * s)}l${r1(Math.cos(a) * s * 2)} ${r1(Math.sin(a) * s * 2)}`; }
    out += `<path d="${line}" stroke="${casing}" stroke-width="${r1(size + 2.6)}"/><path d="${line}" stroke="${ply[1]}" stroke-width="${size}" stroke-linecap="round"/><path d="${twist}" stroke="${ply[2]}" stroke-width="1.300" opacity=".75"/>`;
  }
  return `<g fill="none" stroke-linejoin="round">${out}</g>`;
}

/** The end of a thread that came apart: it did not get there. */
const frayed = (x, y, a, ply) => [[-34, 26, -7], [-8, 32, 4], [16, 27, -4], [40, 22, 6]].map(([turn, long, curl], i) => `<path d="M${r1(x - 3)} ${r1(y - 2)}q${r1(Math.cos(((a + turn * 0.4) * Math.PI) / 180) * long * 0.6)} ${r1(Math.sin(((a + turn * 0.4) * Math.PI) / 180) * long * 0.6 + curl)} ${r1(Math.cos(((a + turn) * Math.PI) / 180) * long)} ${r1(Math.sin(((a + turn) * Math.PI) / 180) * long)}" fill="none" stroke="${ply[i % 2 ? 2 : 1]}" stroke-width="2.400" stroke-linecap="round"/>`).join('');
/** A knot at (x, y) and a short end behind it: it got there. */
const knot = (x, y) => through([[x, y], [x + 16, y - 5], [x + 25, y - 13], [x + 18, y - 19], [x + 11, y - 9], [x + 14, y + 6], [x + 23, y + 8], [x + 27, y - 5], [x + 20, y - 12], [x + 13, y - 1], [x + 24, y + 3], [x + 44, y - 2], [x + 58, y + 3]]).replace(/^M[^C]*/, '');

// ------------------------------------------------------------------- the name, as one line

const nn = (x) => `C${x + 8} -75 ${x + 20} -102 ${x + 36} -102C${x + 51} -102 ${x + 50} -84 ${x + 47} -58C${x + 45} -38 ${x + 43} -20 ${x + 42} 2C${x + 46} -50 ${x + 62} -102 ${x + 87} -102C${x + 105} -102 ${x + 101} -78 ${x + 97} -50C${x + 93} -20 ${x + 94} 2 ${x + 111} 2C${x + 127} 2 ${x + 138} -20 ${x + 146} -45`;
const ss = (x) => `C${x + 10} -70 ${x + 24} -90 ${x + 33} -112C${x + 34} -80 ${x + 66} -64 ${x + 66} -31C${x + 66} -8 ${x + 48} 3 ${x + 29} 2C${x + 16} 1 ${x + 6} -5 ${x + 3} -16`;
const bowl = (x) => `M${x + 86} -80C${x + 76} -100 ${x + 60} -103 ${x + 46} -102C${x + 18} -99 ${x + 2} -70 ${x + 2} -40C${x + 2} -14 ${x + 15} 2 ${x + 34} 2C${x + 60} 2 ${x + 80} -32 ${x + 90} -100`;
/** "Unsnag" in upright units: baseline 0, small letters 100 high. `tail` is where the thread goes after the g. */
const NAME = (tail) => [
  `M-2 -142C-4 -170 16 -186 32 -176C48 -166 38 -120 34 -72C30 -24 46 2 76 2C112 2 130 -44 136 -96L144 -176C140 -130 132 -80 129 -42C127 -12 134 2 150 2C168 2 180 -20 188 -45${nn(188)}${ss(334)}`,
  `M374 1C404 2 420 -16 432 -45${nn(432)}`,
  `${bowl(574)}C662 -80 658 -60 656 -38C654 -12 658 2 673 2C689 2 700 -18 708 -45`,
  `${bowl(706)}C792 -60 788 -10 784 24C778 72 758 100 732 100C708 100 706 74 724 56${tail}`,
];

// ------------------------------------------------------------------- pictures

const LINE = ['Finds where AI', 'agents get stuck', 'on your website,', 'and fixes it.'];

/** A thread that comes from the left, gets into loops that lie over each other, and leaves to the top, or along the points in `out`. */
function snarl(seed, [x0, y0], [cx, cy], [x1, y1], { turns = 5.5, small = 26, big = 82, out = [[x1 - 8, y1 + 74], [x1, y1 + 30], [x1, y1]] } = {}) {
  const d = dice(seed), p = [[x0, y0], [x0 + (cx - x0) * 0.45, y0 - 4]];
  let r = big * 0.8, dx = 0, dy = 0, a = 2.2;
  for (let k = 0; k < turns * 9; k++) {
    a -= (2 * Math.PI) / 9 * (0.75 + d() * 0.5);
    r = Math.min(big, Math.max(small, r + (d() - 0.5) * 34));
    dx = Math.max(-26, Math.min(26, dx + (d() - 0.5) * 26)); dy = Math.max(-34, Math.min(34, dy + (d() - 0.5) * 34));
    p.push([cx + dx + Math.cos(a) * r * 0.86, cy + dy + Math.sin(a) * r * 1.12]);
  }
  p.push(...out);
  return through(p);
}

/** The name in chain stitch with a caught thread on its left. The still picture is complete; where motion is welcome it is sewn once. */
function sewn(c, name, caught, { start = 0.5, pace = 0.0155 } = {}) {
  const rnd = dice(11), rows = [];
  let n = 0;
  for (const d of name) { const from = n; const row = chain(d, 'o', rnd, { more: (i) => ` class="k" style="animation-delay:${r2(start + (from + i) * pace)}s"` }); rows.push({ ...row, from }); n += row.count; }
  const end = start + n * pace, hook = walk(name[0], 4)[0];
  const style = `.chalk,.needle{opacity:0}@media (prefers-reduced-motion:no-preference){.k{animation:k .09s both}.under{stroke-dasharray:1 3;animation:under linear both}.chalk{animation:chalk ${r2(end)}s both}.caught{transform-origin:${r1(hook.x)}px ${r1(hook.y)}px;animation:sway 6.5s ease-in-out both}@supports (offset-path:path("M0 0L1 1")){.needle{offset-path:path("${rows.map((r) => r.line).join('')}");offset-rotate:0deg;animation:run ${r2(n * pace)}s ${start}s linear both,seen ${r2(end + 0.35)}s both}}}`
    + '@keyframes k{from{opacity:0}}@keyframes under{from{stroke-dashoffset:1.02}to{stroke-dashoffset:0}}@keyframes chalk{0%,92%{opacity:.9}100%{opacity:0}}@keyframes run{from{offset-distance:0%}to{offset-distance:100%}}@keyframes seen{0%,90%{opacity:1}100%{opacity:0}}@keyframes sway{0%,100%{transform:rotate(0)}12%{transform:rotate(1.6deg)}30%{transform:rotate(-1.3deg)}48%{transform:rotate(.9deg)}66%{transform:rotate(-.5deg)}84%{transform:rotate(.2deg)}}';
  const body = `<g fill="none" stroke-linecap="round" stroke-linejoin="round" stroke="${c.shade}" filter="url(#soft)"><g stroke-width="21" opacity=".5" transform="translate(3 5)">${rows.map((r) => `<path d="${r.line}" pathLength="1" class="under" style="animation-duration:${r2(r.count * pace)}s;animation-delay:${r2(start + r.from * pace)}s"/>`).join('')}</g><path class="caught" d="${caught}" stroke-width="8" opacity=".5" transform="translate(6 9)"/></g>`
    + `<g class="chalk" fill="none" stroke="${c.chalk}" stroke-linecap="round">${name.map((d) => `<path d="${d}" stroke-width="3.600" stroke-dasharray="7 1.400 12 1 4 1.800"/>`).join('')}</g><g class="caught">${yarn(caught, c.blue)}</g>${rows.map((r) => r.body).join('')}`
    + `<g class="needle"><path d="M4 9L118 -52l3 5L9 16z" fill="${c.shade}" opacity=".45"/><path d="M0 0L112 -67c5 -3 11 1 8 6c-1 2 -3 3 -5 4z" fill="#dfe6ee" stroke="#59657a" stroke-width="1.200"/><path d="M98 -56l12 -7" stroke="#59657a" stroke-width="3" stroke-linecap="round"/><path d="M8 -4L96 -57" stroke="#fff" stroke-width="1.500"/><path d="M104 -60c14 -6 22 8 34 -2c12 -10 6 -26 22 -30" fill="none" stroke="${c.orange[0]}" stroke-width="7.500" stroke-linecap="round"/><path d="M104 -60c14 -6 22 8 34 -2c12 -10 6 -26 22 -30" fill="none" stroke="${c.orange[1]}" stroke-width="5.200" stroke-linecap="round"/></g>`;
  return { style, body, defs: `${links(c.orange, 'o')}<filter id="soft" x="-5%" y="-5%" width="110%" height="115%"><feGaussianBlur stdDeviation="2.200"/></filter>` };
}

export function banner(c) {
  const s = new Sheet(), W = 1280, H = 360, k = 0.9;
  const lean = (x, y) => [188 + (x - y * 0.25) * k, 204 + y * k];
  const name = NAME('C748 34 796 34 836 52').map((d) => bend(d, lean));
  // From the g the seam runs on, under the words, to the edge of the cloth.
  const last = walk(name[3], 4).at(-1), hook = walk(name[0], 4)[0];
  name[3] += `C${r1(last.x + 70)} ${r1(last.y + 32)} ${r1(last.x + 190)} 296 1290 288`;
  const base = cloth(c, W, H), art = sewn(c, name, snarl(7, [-6, 262], [112, 214], [hook.x, hook.y]));
  const words = LINE.map((l, i) => s.text(962, 82 + i * 47, 43, l, { fill: c.ink })).join('');
  return page(W, H, 'Unsnag. Finds where AI agents get stuck on your website, and fixes it.', `${base.defs}${art.defs}<clipPath id="in"><path d="M-9 0H1271V360H-9z"/></clipPath>${s.defs}`, `${base.body}<g clip-path="url(#in)">${art.body}</g>${words}`, art.style);
}

/** A cut-out of the demo shop's first page (demo/shop.mjs), a bit larger than life. `on`: the heart is pressed. */
function shop(s, id, w, h, on) {
  const z = 1.9, x = 26, t = 113, b = 42 * z;
  let grid = '';
  for (let i = 1; i * 12 * z < w; i++) grid += `<path d="M${r1(i * 24 * z - 8)} 0v${h}" stroke="${i % 5 === 2 ? '#2b6c5a' : '#1f5b4b'}" stroke-width="${i % 5 === 2 ? 3.4 : 1.8}"/>`;
  for (let i = 1; i * 12 * z < h; i++) grid += `<path d="M0 ${r1(i * 24 * z - 20)}h${w}" stroke="${i % 5 === 3 ? '#2b6c5a' : '#1f5b4b'}" stroke-width="${i % 5 === 3 ? 3.4 : 1.8}"/>`;
  const icon = (left, fill, d, full) => `<rect x="${r1(left)}" y="${t}" width="${r1(b)}" height="${r1(b)}" rx="15" fill="${fill}"/><path d="${d}" transform="translate(${r1(left + b / 2 - 12 * 1.74)} ${r1(t + b / 2 - 12 * 1.74)})scale(1.74)" fill="${full ? '#f3f7f1' : 'none'}" stroke="#f3f7f1" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>`;
  return {
    defs: `<clipPath id="${id}"><rect width="${w}" height="${h}" rx="10"/></clipPath>`,
    body: `<g clip-path="url(#${id})"><rect width="${w}" height="${h}" fill="#17493c"/><g fill="none">${grid}</g><g transform="translate(26 -486)scale(5.07)"><rect x="24" y="24" width="76" height="76" rx="10" fill="#000" opacity=".25" transform="rotate(-7 60 60)"/><rect x="22" y="22" width="76" height="76" rx="10" fill="#7d9a3c" transform="rotate(-7 60 60)"/><rect x="30" y="30" width="60" height="60" rx="6" fill="none" stroke="#fff" stroke-opacity=".6" stroke-width="3" stroke-dasharray="7 5" transform="rotate(-7 60 60)"/></g>${s.text(x, 64, 38, 'Iron-on patch', { face: 'bold', fill: '#f3f7f1' })}${s.text(x, 99, 31, '$3.80', { fill: '#a9c9bd' })}${icon(x, on ? '#ff5a3d' : '#0f372d', 'M12 20.5 3.8 12.4a5 5 0 0 1 7.1-7l1.1 1.1 1.1-1.1a5 5 0 0 1 7.1 7z', on)}${icon(x + b + 15, '#0f372d', 'M5 8h14l1 13H4zM8.5 10.5V7a3.5 3.5 0 0 1 7 0v3.5')}</g>`,
    heart: [x + b / 2, t + b / 2],
  };
}

/** A name tape as it is sewn into clothes, with words woven in. Gives {body, w}. */
function tape(s, x, y, size, words, ply, rnd) {
  const w = s.wide(words, size, 'code') + size * 2.2, h = size * 1.72;
  let weave = '';
  for (let i = 3; i < h - 2; i += 3.4) weave += `M${r1(x + 1)} ${r1(y + i + rnd() * 0.6)}h${r1(w - 2)}`;
  const cross = (cx) => `M${r1(cx - 6)} ${r1(y + h * 0.26)}l${r1(11 + rnd() * 2)} ${r1(h * 0.44)}M${r1(cx + 6)} ${r1(y + h * 0.24)}l${r1(-12 + rnd() * 2)} ${r1(h * 0.5)}`;
  return { w, h, body: `<path d="M${r1(x + 4)} ${r1(y + 6)}h${r1(w)}v${r1(h)}h${r1(-w)}z" fill="#000" opacity=".22"/><path d="M${r1(x)} ${r1(y)}h${r1(w)}v${r1(h)}h${r1(-w)}z" fill="#f7f4ea"/><path d="${weave}" stroke="#d9d3c0" stroke-width="1" fill="none" opacity=".8"/><path d="M${r1(x + size * 0.86)} ${r1(y)}v${r1(h)}M${r1(x + w - size * 0.86)} ${r1(y)}v${r1(h)}" stroke="#c9c2ab" stroke-width="1.500"/><path d="${cross(x + size * 0.43)}${cross(x + w - size * 0.43)}" stroke="${ply[0]}" stroke-width="5.400" stroke-linecap="round"/><path d="${cross(x + size * 0.43)}${cross(x + w - size * 0.43)}" stroke="${ply[1]}" stroke-width="3.600" stroke-linecap="round"/>${s.text(x + size * 1.1, y + h * 0.5 + size * 0.32, size, words, { face: 'code', fill: '#17231f' })}` };
}

const DIGITS = {
  1: ['M2 -70L34 -106L34 4'],
  2: ['M3 -76C4 -114 62 -114 62 -76C62 -46 22 -28 3 0L68 0'],
  3: ['M5 -88C16 -110 58 -110 58 -79C58 -58 40 -54 26 -54C48 -54 65 -46 65 -27C65 9 14 9 1 -15'],
  4: ['M16 -108C12 -84 6 -58 2 -36L78 -36', 'M54 -74L54 6'],
};
const digit = (n, x, y, k, name, rnd) => DIGITS[n].map((d) => chain(bend(d, (a, b) => [x + (a - b * 0.12) * k, y + b * k]), name, rnd)).map((r) => ({ ...r }));

export function how(c, N) {
  const s = new Sheet(), rnd = dice(5), W = 1280, step = 234, top = 28, H = top * 2 + step * 4 - 26, w = 430, h = 206, left = 44, tx = 616;
  const base = cloth(c, W, H, { seed: 21 });
  const t = N.shop.show;
  let defs = '', under = '', body = '';
  const shade = (d, width, dx = 5, dy = 8) => { under += `<path d="${d}" stroke-width="${width}" transform="translate(${dx} ${dy})"/>`; };
  const steps = [
    ['AI visitors try real tasks', 'on your website.'],
    ['Unsnag presses what is', 'unclear, to see what it does.'],
    ['A strong AI writes the missing', 'name. The page looks the same.'],
    ['New visitors try again.', 'Only what helps stays.'],
  ];
  steps.forEach((words, i) => {
    const y = top + i * step, crop = shop(s, `crop${i}`, w, h, i === 1 || i === 3), [hx, hy] = [left + crop.heart[0], y + crop.heart[1]];
    defs += crop.defs;
    under += `<rect x="${left}" y="${y}" width="${w}" height="${h}" rx="10" fill="${c.shade}" stroke="none" transform="translate(5 8)"/>`;
    body += `<g transform="translate(${left} ${y})">${crop.body}</g>`;
    const rows = digit(i + 1, 512, y + 98, 0.84, i < 2 ? 'b' : 'o', rnd);
    rows.forEach((r) => shade(r.line, 20, 3, 5));
    body += rows.map((r) => r.body).join('');
    body += words.map((l, k) => s.text(tx, y + 50 + k * 50, 46, l, { face: 'bold', fill: c.ink })).join('');
    if (i === 0) {
      const caught = through([[-50, 178], [4, 184], [62, 206], [122, 174], [112, 120], [60, 107], [15, 134], [22, 188], [80, 213], [142, 184], [156, 124], [208, 95], [262, 110], [268, 160], [220, 186], [180, 152], [206, 106], [270, 88], [318, 118], [298, 168], [246, 172], [236, 128], [292, 104], [346, 132], [376, 156]].map(([a, b]) => [left + a, y + b]));
      shade(caught, 8); body += yarn(caught, c.blue) + frayed(left + 376, y + 156, 38, c.blue);
      body += s.text(tx, y + 168, 36, 'The heart is read as', { fill: c.ink });
      body += tape(s, tx + s.wide('The heart is read as ', 36) + 6, y + 128, 32, 'generic', c.blue, rnd).body;
    }
    if (i === 1) {
      body += `<path d="M0 0L0 58L14 45L24 68L35 63L25 41L44 40z" transform="translate(${r1(hx + 6)} ${r1(hy + 4)})" fill="#fff" stroke="#17231f" stroke-width="4" stroke-linejoin="round"/>`;
      body += s.text(tx, y + 168, 36, 'Here: saved. Pressed again: not saved.', { fill: c.ink });
    }
    if (i === 2) {
      const tp = tape(s, 482, y + 128, 31, 'button "Save Iron-on patch for later"', c.orange, rnd);
      const led = `M${r1(hx)} ${r1(hy)}C${r1(hx + 34)} ${r1(hy - 78)} ${r1(hx + 250)} ${r1(hy - 66)} 496 ${r1(y + 156)}`;
      shade(led, 8); body += yarn(led, c.orange) + tp.body;
    }
    if (i === 3) {
      const free = `M-6 ${r1(hy + 34)}C${r1(hx - 40)} ${r1(hy + 34)} ${r1(hx + 60)} ${r1(hy + 24)} ${r1(hx + 220)} ${r1(hy + 28)}C${r1(hx + 460)} ${r1(hy + 34)} ${r1(hx + 760)} ${r1(hy + 40)} 1180 ${r1(hy + 34)}${knot(1180, hy + 34)}`;
      shade(free, 8); body += yarn(free, c.orange, { piece: 14 });
      body += s.text(tx, y + 160, 36, `This task: ${t.before} of ${t.tries} tries before, ${t.after} of ${t.tries} now.`, { fill: c.ink });
    }
  });
  return page(W, H, `How Unsnag works. 1: ${steps.map((x) => x.join(' ')).join(' ').replace(/(Unsnag presses)/, '2: $1').replace(/(A strong)/, '3: $1').replace(/(New visitors)/, '4: $1')}`, `${base.defs}${defs}${links(c.orange, 'o')}${links(c.blue, 'b')}<filter id="soft" x="-5%" y="-5%" width="110%" height="110%"><feGaussianBlur stdDeviation="2.200"/></filter>${s.defs}`,
    `${base.body}<g fill="none" stroke-linecap="round" stroke-linejoin="round" stroke="${c.shade}" filter="url(#soft)" opacity=".5">${under}</g>${body}`);
}

/** Tries that worked, before and with the fixes. Each thread is as long as its share, a measuring tape is the scale. */
export function numbers(c, N) {
  const s = new Sheet(), rnd = dice(9), rows = N.chart.map((k) => N[k]), W = 1280, x0 = 486, x1 = 1218 - Math.max(...rows.map((r) => s.wide(`${r.tries} of ${r.tries}`, 38, 'bold'))), what = new Map(rows.map((r) => [r, s.lines(r.what, 31, x0 - 44 - 26)])), more = (r) => (what.get(r).length - 1) * 36, tall = (r) => (r.hold ? 196 : 124) + more(r);
  const kept = (r) => r.hold.what || 'tasks the fixing AI never saw';
  const floor = 126 + rows.reduce((n, r) => n + tall(r), 0), H = floor + 100;
  const base = cloth(c, W, H, { seed: 33 }), at = (share) => x0 + (x1 - x0) * share;
  let under = '', body = '';
  // A label may lie over the line for 100 %, so it brings its own bit of cloth.
  const label = (x, y, size, words, face) => s.text(x, y, size, words, { face, fill: c.cloth, more: ` stroke="${c.cloth}" stroke-width="300" stroke-linejoin="round"` }) + s.text(x, y, size, words, { face, fill: c.ink });
  const bar = (part, of, y, name) => { const r = chain(`M${x0 + 4} ${y}L${r1(at(part / of) - 10)} ${y}`, name, rnd); under += `<path d="${r.line}" stroke-width="20" transform="translate(3 5)"/>`; body += r.body + label(at(part / of) + 16, y + 13, 38, `${part} of ${of}`, 'bold'); };
  const thin = (part, of, y, ply) => { const d = `M${x0} ${y}L${r1(at(part / of) - 3)} ${y}`; under += `<path d="${d}" stroke-width="8" transform="translate(3 5)"/>`; body += yarn(d, ply) + label(at(part / of) + 16, y + 10, 31, `${part} of ${of}`, 'text'); };
  body += s.text(44, 92, 52, 'Tries that worked', { face: 'bold', fill: c.ink });
  let x = x0;
  for (const [name, words] of [['b', 'before'], ['o', 'with the fixes']]) { const r = chain(`M${x + 4} 78L${x + 66} 78`, name, rnd); under += `<path d="${r.line}" stroke-width="20" transform="translate(3 5)"/>`; body += r.body + s.text(x + 88, 90, 38, words, { fill: c.ink }); x += 88 + s.wide(words, 38) + 44; }
  let y = 148;
  for (const r of rows) {
    body += s.text(44, y + 32, 42, r.name, { face: 'bold', fill: c.ink }) + what.get(r).map((l, i) => s.text(44, y + 68 + i * 36, 31, l, { fill: c.ink })).join('');
    bar(r.before, r.tries, y + 18, 'b');
    bar(r.after, r.tries, y + 58, 'o');
    if (r.hold) {
      const at = y + more(r);
      body += s.text(44, at + 126, 31, kept(r), { fill: c.ink });
      thin(r.hold.before, r.hold.tries, at + 102, c.bars[0]);
      thin(r.hold.after, r.hold.tries, at + 134, c.bars[1]);
    }
    y += tall(r);
  }
  // The tape: a tick for every 2 %, a longer one for every 10 %.
  let ticks = '';
  for (let p = 0; p <= 50; p++) ticks += `M${r1(at(p / 50))} ${floor}v${p % 10 === 0 ? 22 : p % 5 === 0 ? 16 : 9}`;
  const scale = `<path d="M${x0 - 27} ${floor + 7}H${x1 + 64}v56H${x0 - 27}z" fill="${c.shade}" opacity=".6"/><path d="M${x0 - 34} ${floor}H${x1 + 58}v56H${x0 - 34}z" fill="${c.tape}"/><path d="M${x0 - 34} ${floor}h20v56h-20z" fill="#b98a1d"/><circle cx="${x0 - 24}" cy="${floor + 28}" r="4.500" fill="${c.tick}"/><path d="${ticks}" stroke="${c.tick}" stroke-width="2.600"/>${[0, 20, 40, 60, 80, 100].map((p) => s.text(at(p / 100), floor + 49, 28, p === 100 ? '100 %' : String(p), { face: 'bold', fill: c.tick, at: 'middle' })).join('')}`;
  const about = `Tries that worked, before and with the fixes. ${rows.map((r) => `${r.name}: ${r.before} of ${r.tries}, then ${r.after} of ${r.tries}.${r.hold ? ` ${kept(r)[0].toUpperCase()}${kept(r).slice(1)}: ${r.hold.before} of ${r.hold.tries}, then ${r.hold.after} of ${r.hold.tries}.` : ''}`).join(' ')}`;
  return page(W, H, about, `${base.defs}${links(c.bars[1], 'o')}${links(c.bars[0], 'b')}<filter id="soft" x="-5%" y="-5%" width="110%" height="110%"><feGaussianBlur stdDeviation="2.200"/></filter>${s.defs}`,
    `${base.body}<path d="M${x0} 134V${floor}M${x1} 134V${floor}" stroke="${c.seam}" stroke-width="1.500"/><g fill="none" stroke-linecap="round" stroke="${c.shade}" filter="url(#soft)" opacity=".5">${under}</g>${body}${scale}`);
}

/** The picture that shows when somebody shares the link. The same art as the banner, larger. */
export function social(c) {
  const s = new Sheet(), W = 1280, H = 640, k = 0.9;
  const lean = (x, y) => [188 + (x - y * 0.25) * k, 204 + y * k];
  const name = NAME('C748 34 796 34 836 46').map((d) => bend(d, lean)), last = walk(name[3], 4).at(-1), hook = walk(name[0], 4)[0];
  name[3] += `C${r1(last.x + 40)} ${r1(last.y + 10)} ${r1(last.x + 80)} ${r1(last.y + 26)} 1090 268`;
  const base = cloth(c, W, H, { seed: 3, edge: 0 }), art = sewn(c, name, snarl(7, [-30, 262], [112, 214], [hook.x, hook.y]));
  return page(W, H, 'Unsnag', `${base.defs}${art.defs}${s.defs}`, `${base.body}<g transform="translate(-4 34)scale(1.27)">${art.body}</g>${['Finds where AI agents get stuck', 'on your website, and fixes it.'].map((l, i) => s.text(292, 508 + i * 68, 62, l, { fill: c.ink })).join('')}<defs>${s.defs}</defs>`, art.style.replace(/@media.*/, ''));
}

// ------------------------------------------------------------------- diagrams for the docs

const STEEL = ['#59657a', '#dfe6ee', '#fff'];
const COPPER = ['#6e3a17', '#b9713c', '#f0b98a'];

/** Everything that lies on the cloth casts one soft shadow. `flat` takes an area, `line` a thread. */
class Shadow {
  body = '';
  constructor(color) { this.color = color; }
  flat(d, dx = 5, dy = 8) { this.body += `<path d="${d}" fill="${this.color}" stroke="none" transform="translate(${dx} ${dy})"/>`; }
  line(d, width = 8, dx = 4, dy = 7) { this.body += `<path d="${d}" stroke-width="${width}" transform="translate(${dx} ${dy})"/>`; }
  get all() { return `<g fill="none" stroke-linecap="round" stroke-linejoin="round" stroke="${this.color}" filter="url(#soft)" opacity=".5">${this.body}</g>`; }
}
const SOFT = '<filter id="soft" x="-5%" y="-5%" width="110%" height="110%"><feGaussianBlur stdDeviation="2.200"/></filter>';

/** A thread that ends in a needle. The needle shows where it goes. */
function pull(d, ply, shadow) {
  const { x, y, a } = walk(d, 4).at(-1), turn = `translate(${r1(x)} ${r1(y)})rotate(${r1(a)})`;
  const needle = 'M70 0C62 -3.600 30 -5 0 -5C-13 -5 -13 5 0 5C30 5 62 3.600 70 0z';
  shadow.line(d);
  shadow.body += `<path d="${needle}" fill="${shadow.color}" stroke="none" transform="translate(4 7)${turn}"/>`;
  return `${yarn(d, ply)}<g transform="${turn}"><path d="${needle}" fill="${STEEL[1]}" stroke="${STEEL[0]}" stroke-width="1.400"/><path d="M-7 0h13" stroke="${STEEL[0]}" stroke-width="3" stroke-linecap="round"/><path d="M12 -1.800L58 -1.200" stroke="${STEEL[2]}" stroke-width="1.500"/><path d="M-1 -1c5 -9 -9 -13 -18 -8" fill="none" stroke="${ply[0]}" stroke-width="7.500" stroke-linecap="round"/><path d="M-1 -1c5 -9 -9 -13 -18 -8" fill="none" stroke="${ply[1]}" stroke-width="5" stroke-linecap="round"/></g>`;
}

/** A pocket, sewn on with two rows of orange thread and two rivets. */
function pocket(c, x, y, w, h, shadow) {
  const shape = (i, top = i) => `M${x + i} ${y + top}H${x + w - i}V${y + h - 40 - i * 0.7}L${x + w / 2} ${y + h - i}L${x + i} ${y + h - 40 - i * 0.7}z`;
  const inner = (i) => shape(i).replace(/^M\S+ \S+H(\S+)V(\S+)(L.*)z$/, (_, right, low, rest) => `M${right} ${y + 34}V${low}${rest}V${y + 34}`);
  shadow.flat(shape(0));
  const rivet = (cx) => `<circle cx="${cx}" cy="${y + 18}" r="8.500" fill="${COPPER[1]}" stroke="${COPPER[0]}" stroke-width="1.600"/><circle cx="${cx}" cy="${y + 18}" r="3.600" fill="none" stroke="${COPPER[0]}" stroke-width="1.600"/><path d="M${cx - 5} ${y + 14}a6.500 6.500 0 0 1 6 -3" stroke="${COPPER[2]}" stroke-width="1.800" fill="none" stroke-linecap="round"/>`;
  return `<g fill="none" stroke-linejoin="round"><path d="${shape(0)}" fill="${c.patch}" stroke="${c.seam}" stroke-width="2.500"/><path d="${shape(0)}" fill="url(#twill)" opacity=".4"/><g stroke="${c.orange[1]}" stroke-width="3" stroke-dasharray="11 6.500" stroke-linecap="butt"><path d="${inner(9)}"/><path d="${inner(18)}"/><path d="M${x + 9} ${y + 34}H${x + w - 9}"/></g>${rivet(x + 20)}${rivet(x + w - 20)}</g>`;
}

/** A belt loop: a small strip of cloth over a thread, held at both ends. */
function strap(c, x, y, w, h, shadow) {
  shadow.flat(`M${x} ${y}h${w}v${h}h${-w}z`, 4, 6);
  const long = w > h, tack = (at) => { let d = ''; for (let i = 0; i < 7; i++) { const t = 5 + (i * ((long ? h : w) - 10)) / 6, z = i % 2 ? 5 : -5; d += `${i ? 'L' : 'M'}${r1(long ? at + z : x + t)} ${r1(long ? y + t : at + z)}`; } return d; };
  return `<path d="M${x} ${y}h${w}v${h}h${-w}z" fill="${c.seam}" stroke="${c.shade}" stroke-width="1.500"/><path d="M${x} ${y}h${w}v${h}h${-w}z" fill="url(#twill)" opacity=".7"/><path d="${long ? tack(x + 11) + tack(x + w - 11) : tack(y + 11) + tack(y + h - 11)}" fill="none" stroke="${c.orange[1]}" stroke-width="2.600" stroke-linejoin="round" stroke-linecap="round"/>`;
}

/** The parts and what they hand to each other. */
export function parts(c) {
  const s = new Sheet(), rnd = dice(17), sh = new Shadow(c.shade), W = 1280, top = 136, H = 970 + top, w = 424, h = 286, x0 = 44, x1 = W - 44 - w, y0 = 44, y1 = 538;
  const base = cloth(c, W, H, { seed: 41 });
  let body = '';
  const part = (x, y, name, who, what) => {
    body += pocket(c, x, y, w, h, sh) + s.text(x + 38, y + 92, 50, name, { face: 'bold', fill: c.ink }) + s.text(x + 38, y + 134, 34, who, { fill: c.ink, more: ' opacity=".82"' });
    body += s.lines(what, 34, w - 72).map((l, i) => s.text(x + 38, y + 184 + i * 40, 34, l, { fill: c.ink })).join('');
  };
  part(x0, y0, 'Visitors', 'a small AI', 'Try real tasks on copies of your website.');
  part(x1, y0, 'Prober', 'code, no AI', 'Presses unclear things on a copy, twice.');
  part(x1, y1, 'Fixer', 'a strong AI', 'Writes hidden names, roles and states.');
  part(x0, y1, 'Checks', 'code, and a strong AI', 'Allowed? True? Does the page look the same?');

  // The pages in the middle: three sheets of the demo shop's cutting mat.
  const sheet = (turn, dx, dy, top) => {
    let grid = '';
    for (let i = 1; i < 9; i++) grid += `M${i * 32} 0v176`;
    for (let i = 1; i < 6; i++) grid += `M0 ${i * 32}h272`;
    sh.flat(`M${504 + dx} ${362 + dy}h272v176h-272z`, 4, 7);
    return `<g transform="translate(${504 + dx} ${362 + dy})rotate(${turn} 136 88)"><rect width="272" height="176" rx="7" fill="#17493c"/><path d="${grid}" stroke="#23604f" stroke-width="1.800" fill="none"/><rect width="272" height="176" rx="7" fill="none" stroke="#0f3329" stroke-width="1.500"/>${top ? s.text(136, 74, 42, 'Kept pages', { face: 'bold', fill: '#f3f7f1', at: 'middle' }) + s.text(136, 114, 32, 'and where visitors', { fill: '#f3f7f1', at: 'middle' }) + s.text(136, 149, 32, 'got stuck', { fill: '#f3f7f1', at: 'middle' }) : ''}</g>`;
  };
  const pages = sheet(-7, -6, 2) + sheet(5, 5, -3) + sheet(-1, 0, 0, true);

  const say = (x, y, lines, at = 'start') => lines.map((l, i) => s.text(x, y + i * 38, 34, l, { fill: c.ink, at })).join('');
  const right = x0 + w, left = x1;
  const threads = [
    [`M${right - 6} 196C${right + 70} 188 ${right + 122} 214 ${right + 126} 280`, c.blue],
    [`M688 364C692 250 700 208 ${left - 76} 196`, c.blue],
    [`M${left + 60} ${y0 + h - 24}C${left + 58} 392 ${left + 52} 430 ${left + 44} 446C${left + 36} 459 ${left + 30} 458 ${left + 22} 458`, c.blue],
    [`M700 532C700 584 706 634 ${left - 76} 646`, c.blue],
    [`M${left + 6} 716C${left - 80} 708 ${left - 170} 726 ${right + 74} 716`, c.orange],
    [`M${right - 6} 790C${right + 90} 782 ${right + 170} 802 ${left - 74} 790`, c.blue],
    [`M${x0 + 96} ${y1 + 8}C${x0 + 90} 492 ${x0 + 102} 456 ${x0 + 96} 408`, c.orange],
  ].map(([d, ply]) => pull(d, ply, sh)).join('');
  const labels = say(right + 20, 110, ['every', 'page']) + say(left - 20, 110, ['what is', 'unclear'], 'end') + say(left + 90, 424, ['what it does']) + say(676, 606, ['all of it'], 'end')
    + say(W / 2, 698, ['fixes'], 'middle') + say(W / 2, 842, ['what is wrong'], 'middle') + say(x0 + 126, 466, ['what passed']);

  // Out of the checks come the files.
  const from = x0 + w / 2, ty = H - top - 94;
  const files = tape(s, 0, 0, 31, 'unsnag.patch.json', c.orange, rnd).w, second = tape(s, 0, 0, 31, 'unsnag.js', c.orange, rnd).w, tx = W - 52 - second - 22 - files;
  const out = `M${from} ${y1 + h - 26}C${from - 4} ${ty - 4} ${from - 4} ${ty + 24} ${from + 38} ${ty + 27}`;
  body += pages + threads + pull(out, c.orange, sh) + labels + say(from + 124, ty + 38, ['the best ones']) + tape(s, tx, ty, 31, 'unsnag.patch.json', c.orange, rnd).body + tape(s, tx + files + 22, ty, 31, 'unsnag.js', c.orange, rnd).body;

  // Above the pockets: the way in for an AI that builds a website.
  const up = 44 - top, door = tape(s, from + 112, up, 31, 'unsnag mcp', c.blue, rnd);
  body += pull(`M${from + 130} ${up + 27}C${from + 62} ${up + 14} ${from - 2} ${up + 6} ${from} ${up + 56}`, c.blue, sh) + door.body + say(from + 134 + door.w, up + 38, ['for an AI that builds a website']);
  return page(W, H, 'The parts of Unsnag and what they hand to each other', `${base.defs}${SOFT}${s.defs}`, `${base.body}<g transform="translate(0 ${top})">${sh.all}${body}</g>`);
}

/** One run as one thread: caught at first, then round by round until it runs straight. The numbers are those of the demo shop. */
export function loop(c, N) {
  const s = new Sheet(), rnd = dice(23), sh = new Shadow(c.shade), { shop: r } = N, W = 1280, H = 660, y = 290, done = r.rounds.length;
  const base = cloth(c, W, H, { seed: 47 }), wide = 236, first = 330;
  const say = (x, at, size, words, face, more) => s.text(x, at, size, words, { face, fill: c.ink, at: 'middle', more });
  // A loop as in handwriting: past its middle, up, around and down, and on to the right.
  const curl = (x) => `C${x + 150} ${y} ${x + wide + 10} ${y - 60} ${x + wide - 6} ${y - 142}C${x + wide - 18} ${y - 238} ${x + 18} ${y - 238} ${x + 6} ${y - 142}C${x - 10} ${y - 60} ${x + 86} ${y} ${x + wide} ${y}`;
  const start = first, end = first + 3 * wide;
  const sewn = chain(`M${start} ${y}${Array.from({ length: done }, (_, i) => curl(start + i * wide)).join('')}${done < 3 ? `L${end} ${y}` : ''}L${W - 104} ${y}`, 'o', rnd);
  sh.line(sewn.line, 20, 3, 6);
  let body = '';
  // Rounds that were not needed are only drawn with chalk.
  for (let i = done; i < 3; i++) body += `<path d="M${start + i * wide} ${y}${curl(start + i * wide)}" fill="none" stroke="${c.chalk}" stroke-width="4" stroke-dasharray="9 5 15 4" stroke-linecap="round" opacity=".85"/>`;
  const caught = snarl(7, [-12, y + 34], [146, y - 84], [], { turns: 5, out: [[start - 96, y - 40], [start - 48, y - 8], [start + 8, y]] });
  sh.line(caught, 8);
  body += yarn(caught, c.blue) + sewn.body;
  for (let i = 0; i < 3; i++) {
    const x = start + i * wide + wide / 2, round = r.rounds[i];
    body += say(x, y - 128, 40, `Round ${i + 1}`, 'bold') + say(x, y - 86, 34, round ? `${round.ok} of ${round.tries}` : 'if needed');
  }
  const knotted = `M${W - 116} ${y}${knot(W - 100, y - 1)}`;
  sh.line(knotted, 8);
  body += yarn(knotted, c.orange, { piece: 14 });
  // A strip of cloth over the thread: the last checks.
  body += strap(c, end + 24, y - 36, 44, 72, sh);
  body += say(end + 46, y - 92, 34, 'last') + say(end + 46, y - 54, 34, 'checks');
  // Below the thread: what happens there.
  const low = y + 112, block = (x, title, lines) => say(x, low, 46, title, 'bold') + lines.map((l, i) => say(x, low + 50 + i * 42, 34, l)).join('');
  body += block(166, 'Before', ['all tasks,', 'no fixes', `${r.before} of ${r.tries} work`]) + block(W - 150, 'After', ['all tasks,', 'new visitors', `${r.after} of ${r.tries} work`]);
  const l0 = start + 10, l1 = end - 10, mid = (l0 + l1) / 2;
  body += `<path d="M${l0} ${low - 74}v16H${l1}v-16" fill="none" stroke="${c.seam}" stroke-width="3" stroke-dasharray="11 6.500"/>`;
  body += block(mid, 'In every round', ['press what is unclear, write fixes,', 'check them, and let new visitors try', 'the tasks the fixing AI may know']);
  body += say(W / 2, H - 40, 32, 'The numbers are tries that worked in the demo shop.', 'text', ' opacity=".82"');
  return page(W, H, 'One run of Unsnag as one thread', `${base.defs}${links(c.orange, 'o')}${SOFT}${s.defs}`, `${base.body}${sh.all}${body}`);
}

/** The way of one fix through all checks. */
export function fix(c) {
  const s = new Sheet(), rnd = dice(29), sh = new Shadow(c.shade), W = 1280, x = 172, top = 218, row = 98;
  const checks = [
    ['Is it allowed?', 'code'], ['Does it find something?', 'code'], ['Does the state follow the page?', 'code'], ['Is the name true?', 'a strong AI'],
    ['Does the page look the same?', 'code'], ['No new accessibility mistakes?', 'axe-core'], ['Does it help?', 'new visitors, all fixes at once'],
  ];
  const H = top + row * checks.length + 132, base = cloth(c, W, H, { seed: 53 }), at = (i) => top + row * i + row / 2;
  let body = '';
  const seam = chain(`M${x} 112L${x} ${H - 72}`, 'o', rnd);
  sh.line(seam.line, 20, 3, 6);
  body += seam.body;
  // The way back: what one of the first six finds wrong goes up to the AI again.
  const back = `M${x - 96} ${at(5)}C${x - 104} ${at(4)} ${x - 90} ${at(1)} ${x - 96} 172`;
  let joins = '';
  checks.forEach(([question, who], i) => {
    const y = at(i);
    if (i < 6) { const d = `M${x - 18} ${y - 6}C${x - 56} ${y - 4} ${x - 92} ${y - 8} ${x - 96} ${y - 44}`; sh.line(d, 7); joins += yarn(d, c.blue, { size: 5.2 }); }
    body += (i ? `<path d="M${x + 76} ${y - row / 2}H${W - 48}" stroke="${c.seam}" stroke-width="3" stroke-dasharray="11 6.500"/>` : '')
      + s.text(x + 84, y + 15, 44, question, { face: 'bold', fill: c.ink }) + s.text(W - 52, y + 13, 36, who, { fill: c.ink, at: 'end' });
    joins += strap(c, x - 46, y - 20, 92, 40, sh);
  });
  body += pull(back, c.blue, sh) + joins;
  const name = tape(s, x - 128, 44, 34, 'button "Save {text:h3} for later"', c.orange, rnd);
  body += name.body + ['What fails goes back to the AI with the reason,', 'two times at most. Then it is thrown away.'].map((l, i) => s.text(x + 84, 154 + i * 42, 34, l, { fill: c.ink })).join('');
  const tied = `M${x} ${H - 72}${knot(x + 8, H - 72)}`;
  sh.line(tied, 8);
  body += yarn(tied, c.orange, { piece: 14 }) + s.text(x + 84, H - 58, 44, 'It stays.', { face: 'bold', fill: c.ink });
  return page(W, H, 'The way of a fix through all checks', `${base.defs}${links(c.orange, 'o')}${SOFT}${s.defs}`, `${base.body}${sh.all}${body}`);
}

/** A sequence diagram, written the way Mermaid reads it: participants, messages and notes. GitHub draws them itself, this is for the PDF. */
export function sequence(c, source) {
  const s = new Sheet(), sh = new Shadow(c.shade), W = 1280, said = source.split('\n').map((l) => l.trim());
  const who = said.map((l) => /^participant (\w+) as (.+)$/.exec(l)).filter(Boolean), gap = 252, at = Object.fromEntries(who.map(([, id], i) => [id, W / 2 + (i - (who.length - 1) / 2) * gap]));
  let y = 176, body = '', heads = '';
  const label = (x, lines) => lines.map((l, i) => { const t = [x, y + i * 34, 30, l]; return s.text(...t, { fill: c.cloth, at: 'middle', more: ` stroke="${c.cloth}" stroke-width="420" stroke-linejoin="round"` }) + s.text(...t, { fill: c.ink, at: 'middle' }); }).join('');
  for (const line of said) {
    const [, from, arrow, to, words] = /^(\w+)(-?->>)(\w+): (.+)$/.exec(line) || [], [, over, note] = /^Note over (\w+): (.+)$/.exec(line) || [];
    if (from) {
      const [a, b] = [at[from], at[to]], way = Math.sign(b - a), lines = s.even(words, 30, Math.abs(b - a) - 16);
      body += label((a + b) / 2, lines);
      y += lines.length * 34 - 8;
      // An answer is a thin thread, a question a strong one.
      body += pull(`M${a} ${y}C${a + way * 40} ${y - 3} ${b - way * 130} ${y + 3} ${b - way * 74} ${y}`, arrow === '->>' ? c.orange : c.blue, sh);
      y += 58;
    } else if (over) {
      const lines = s.even(note, 30, 330), wide = Math.max(...lines.map((l) => s.wide(l, 30))) + 44, d = `M${r1(at[over] - wide / 2)} ${y - 36}h${r1(wide)}v${lines.length * 34 + 22}h${r1(-wide)}z`;
      sh.flat(d, 4, 6);
      body += `<path d="${d}" fill="#f7f4ea"/>${lines.map((l, i) => s.text(at[over], y + 2 + i * 34, 30, l, { fill: '#17231f', at: 'middle' })).join('')}`;
      y += lines.length * 34 + 40;
    }
  }
  const H = y - 8;
  for (const [, id, name] of who) {
    const x = at[id], lines = s.even(name, 32, gap - 50, 'bold'), d = `M${x - gap / 2 + 14} 34h${gap - 28}v84h${28 - gap}z`;
    sh.flat(d);
    heads += `<path d="M${x} 118V${H - 34}" stroke="${c.chalk}" stroke-width="3" stroke-dasharray="9 6 14 5" opacity=".7"/><path d="${d}" fill="${c.patch}" stroke="${c.seam}" stroke-width="2.500"/><path d="M${x - gap / 2 + 22} 42h${gap - 44}v68h${44 - gap}z" fill="none" stroke="${c.orange[1]}" stroke-width="2.600" stroke-dasharray="9 5"/>`
      + lines.map((l, i) => s.text(x, 87 - (lines.length - 1) * 17 + i * 34, 32, l, { face: 'bold', fill: c.ink, at: 'middle' })).join('');
  }
  const base = cloth(c, W, H, { seed: 61 });
  return page(W, H, who.map(([, , name]) => name).join(', '), `${base.defs}${SOFT}${s.defs}`, `${base.body}${sh.all}${heads}${body}`);
}

/** The first page of the PDF: the name, and a pocket that holds the rest. */
export function cover(c, { version, date }) {
  const s = new Sheet(), W = 1240, H = 1754, sh = new Shadow(c.shade), k = 0.9;
  const lean = (x, y) => [188 + (x - y * 0.25) * k, 204 + y * k];
  const name = NAME('C748 34 796 34 836 46').map((d) => bend(d, lean)), last = walk(name[3], 4).at(-1), hook = walk(name[0], 4)[0];
  name[3] += `C${r1(last.x + 40)} ${r1(last.y + 10)} ${r1(last.x + 80)} ${r1(last.y + 26)} 1090 268`;
  const base = cloth(c, W, H, { seed: 3, edge: 0 }), art = sewn(c, name, snarl(7, [-30, 262], [112, 214], [hook.x, hook.y]));
  const x = 128, y = 760, z = 2, bag = pocket(c, 0, 0, (W - 2 * x) / z, 390, sh);
  const words = s.text(x + 84, y + 206, 92, 'Engineering docs', { face: 'bold', fill: c.ink })
    + ['How it is built, and why.', 'What a fix can do.', 'Every setting, command and function.'].map((l, i) => s.text(x + 84, y + 300 + i * 66, 50, l, { fill: c.ink })).join('')
    + tape(s, x + 84, y + 512, 34, `${version}  ${date}`, c.orange, dice(5)).body
    + s.text(x + 84, y + 660, 50, 'Dana Bestun', { face: 'bold', fill: c.ink });
  return page(W, H, 'Unsnag, the engineering docs', `${base.defs}${art.defs}${s.defs}`, `${base.body}<g transform="translate(-4 150)scale(1.23)">${art.body}</g><g transform="translate(${x} ${y})scale(${z})">${sh.all}${bag}</g>${words}`);
}

/** A picture for the PDF. Chrome prints a pattern as a huge bitmap, so here the threads of the cloth are drawn one by one. */
export function onPaper(svg) {
  const [, W, H] = /viewBox="0 0 (\S+) (\S+)"/.exec(svg).map(Number), d = dice(23), by = (a, b) => a + (b - a) * d();
  const color = (id) => new RegExp(`<pattern id="${id}".*?stroke="([^"]+)"`).exec(svg)[1], turn = (28 * Math.PI) / 180, [cos, sin] = [Math.cos(turn), Math.sin(turn)];
  const warp = ['', '', '', ''];
  let flecks = '', clips = '', n = 0;
  for (let x = 0; x < W * cos + H * sin; x += by(5.2, 7.4)) warp[Math.floor(d() * 4)] += `M${r1(x)} ${r1(-W * sin)}V${r1(H * cos)}`;
  for (let i = 0; i < (W * H) / 900; i++) flecks += `M${r1(by(12, W - 16))} ${r1(by(12, H - 12))}l${r1(by(1.6, 5))} ${r1(by(-1.4, 0.4))}`;
  const twill = `<g id="twill" fill="none" stroke="${color('twill')}" transform="rotate(28)">${warp.map((l, i) => `<path d="${l}" stroke-width="${2 + i * 0.5}" opacity="${0.4 + i * 0.15}"/>`).join('')}</g>`;
  const drawn = svg.replace(/<pattern id="(twill|flecks)"[\s\S]*?<\/pattern>/g, (_, id) => (id === 'twill' ? twill : `<path id="flecks" d="${flecks}" stroke="${color('flecks')}" stroke-width="1.5" stroke-linecap="round"/>`))
    .replace(/<path d="([^"]+)" fill="url\(#(twill|flecks)\)" opacity="([^"]+)"\/>/g, (_, shape, id, opacity) => {
      clips += `<clipPath id="cut${++n}"><path d="${shape}"/></clipPath>`;
      return `<g clip-path="url(#cut${n})" opacity="${opacity}"><use href="#${id}"/></g>`;
    });
  return drawn.replace('</defs>', () => `${clips}</defs>`);
}
