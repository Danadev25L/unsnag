#!/usr/bin/env node
/**
 * Loose Ends, a small shop for people who mend their clothes. It is a demo for Unsnag.
 *
 * It looks fine and works fine for people with a mouse. But like many real websites it was built
 * without thinking of anybody who cannot see it: buttons are pictures without names, colours are
 * empty boxes, switches only change their colour, and the way to delete something only shows up
 * under the mouse. All of that is on purpose.
 *
 *   node demo/shop.mjs --port 4000
 */
import { createServer } from 'node:http';

const arg = process.argv.indexOf('--port');
const PORT = Number(arg > 0 ? process.argv[arg + 1] : process.env.PORT) || 4000;

// ------------------------------------------------------------------- the goods

const COLORS = { tomato: '#e4472f', navy: '#27457e', moss: '#7d9a3c', chalk: '#f1f4ee', plum: '#7a3b69', brass: '#d9a62b' };
const ITEMS = [
  { id: 1, name: 'Darning wool', price: 3.2, pic: 'ball', colors: ['tomato', 'moss', 'navy'], sizes: ['10 m', '25 m'], about: 'Soft wool for heels and elbows.', care: 'Wash at 30 degrees, wool programme.' },
  { id: 2, name: 'Shirt buttons', price: 2.5, pic: 'button', colors: ['chalk', 'navy'], sizes: ['9 mm', '11 mm', '15 mm'], about: 'Eight buttons with four holes.', care: 'Do not iron.' },
  { id: 3, name: 'Coat buttons', price: 6.9, pic: 'button', colors: ['brass', 'plum'], sizes: ['20 mm', '28 mm'], about: 'Four heavy buttons for coats.', care: 'Dry clean only.' },
  { id: 4, name: 'Strong thread', price: 4.1, pic: 'spool', colors: ['navy', 'tomato', 'chalk', 'moss'], sizes: ['100 m', '300 m'], about: 'For jeans, bags and tents.', care: 'Wash at 60 degrees.' },
  { id: 5, name: 'Silk thread', price: 5.4, pic: 'spool', colors: ['plum', 'chalk'], sizes: ['50 m'], about: 'Thin and shiny, for seams that must not show.', care: 'Wash by hand, cold.' },
  { id: 6, name: 'Iron-on patch', price: 3.8, pic: 'patch', colors: ['moss', 'navy', 'tomato'], sizes: ['Small', 'Large'], about: 'Holds after two minutes under the iron.', care: 'Wash inside out at 40 degrees.' },
  { id: 7, name: 'Trouser zip', price: 2.9, pic: 'zip', colors: ['navy', 'brass'], sizes: ['12 cm', '18 cm'], about: 'With metal teeth.', care: 'Close it before washing.' },
  { id: 8, name: 'Darning mushroom', price: 9.5, pic: 'mushroom', colors: ['tomato', 'chalk'], sizes: ['One size'], about: 'Beech wood. Holds the hole open while you darn it.', care: 'Wipe with a damp cloth.' },
  { id: 9, name: 'Hem tape', price: 1.9, pic: 'tape', colors: ['chalk', 'plum'], sizes: ['3 m', '10 m'], about: 'Shortens trousers without a needle.', care: 'Wash at 40 degrees.' },
];
const VOUCHERS = { MEND10: 10, FIRSTSTITCH: 15 };
const REPAIRS = ['New zip', 'Hole in knitwear', 'Shorten trousers', 'Lining of a coat'];
/** Today never changes here, so that every try finds the same calendar. */
const TODAY = '2027-01-11';
const TAKEN = new Set(['2027-01-13', '2027-01-19', '2027-01-20', '2027-01-28', '2027-02-03', '2027-02-04', '2027-02-16']);

const state = {
  bag: [{ id: 7, color: 'navy', size: '18 cm', n: 1 }, { id: 9, color: 'chalk', size: '3 m', n: 2 }], saved: [5], gift: false, voucher: '', stars: {}, bookings: [],
  settings: { news: true, sms: false, dark: false }, language: 'English', filter: '', sort: 'New first',
  addresses: [{ id: 1, name: 'Home', street: '12 Canal Street, Leeds' }, { id: 2, name: 'Work', street: '3 Mill Lane, York' }, { id: 3, name: 'Parents', street: '40 Harbour Road, Whitby' }], main: 1,
};

// ---------------------------------------------------------------- the drawings

const draw = {
  ball: (c) => `<circle cx="60" cy="62" r="40" fill="${c}"/><path d="M24 50q36-30 72 4M22 66q38-34 75 8M30 84q30-34 62 0M44 28q-18 34 6 72M70 24q-30 40 4 76" fill="none" stroke="#0003" stroke-width="3"/><path d="M92 86q20 10 14 24" fill="none" stroke="${c}" stroke-width="4"/>`,
  button: (c) => `<circle cx="60" cy="60" r="42" fill="${c}"/><circle cx="60" cy="60" r="31" fill="none" stroke="#0003" stroke-width="4"/>${[[50, 50], [70, 50], [50, 70], [70, 70]].map(([x, y]) => `<circle cx="${x}" cy="${y}" r="5" fill="#0b2b23"/>`).join('')}`,
  spool: (c) => `<rect x="30" y="16" width="60" height="12" rx="3" fill="#c98f52"/><rect x="38" y="28" width="44" height="62" fill="${c}"/><path d="M38 38h44M38 48h44M38 58h44M38 68h44M38 78h44" stroke="#0002" stroke-width="3"/><rect x="30" y="90" width="60" height="12" rx="3" fill="#c98f52"/>`,
  patch: (c) => `<rect x="22" y="22" width="76" height="76" rx="10" fill="${c}" transform="rotate(-7 60 60)"/><rect x="30" y="30" width="60" height="60" rx="6" fill="none" stroke="#fff9" stroke-width="3" stroke-dasharray="7 5" transform="rotate(-7 60 60)"/>`,
  zip: (c) => `<path d="M46 12h28v96H46z" fill="${c}"/><path d="M60 14v92" stroke="#e9d9a0" stroke-width="8" stroke-dasharray="3 3"/><rect x="52" y="34" width="16" height="20" rx="4" fill="#d9a62b"/><rect x="57" y="52" width="6" height="22" rx="3" fill="#d9a62b"/>`,
  mushroom: (c) => `<path d="M18 58a42 36 0 0 1 84 0z" fill="${c}"/><path d="M52 58h16l5 46H47z" fill="#c98f52"/>`,
  tape: (c) => `<circle cx="56" cy="58" r="38" fill="${c}"/><circle cx="56" cy="58" r="15" fill="#17493c"/><path d="M56 96h50v-10H72" fill="${c}"/>`,
};
const svg = (d, k = '') => `<svg viewBox="0 0 24 24" width="22" height="22"${k ? ` class="${k}"` : ''} fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
const ICON = {
  heart: svg('<path d="M12 20.5 3.8 12.4a5 5 0 0 1 7.1-7l1.1 1.1 1.1-1.1a5 5 0 0 1 7.1 7z"/>'), bag: svg('<path d="M5 8h14l1 13H4z"/><path d="M8.5 10.5V7a3.5 3.5 0 0 1 7 0v3.5"/>'), plus: svg('<path d="M12 5v14M5 12h14"/>'), minus: svg('<path d="M5 12h14"/>'),
  left: svg('<path d="m15 5-7 7 7 7"/>'), right: svg('<path d="m9 5 7 7-7 7"/>'), x: svg('<path d="M6 6l12 12M18 6 6 18"/>'), go: svg('<path d="M4 12h15M13 6l6 6-6 6"/>'), dots: svg('<path d="M12 5v.01M12 12v.01M12 19v.01"/>'), gear: svg('<circle cx="12" cy="12" r="3.2"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.2 2.2M16.2 16.2l2.2 2.2M18.4 5.6l-2.2 2.2M7.8 16.2l-2.2 2.2"/>'),
  star: svg('<path d="m12 3.5 2.6 5.5 6 .8-4.4 4.2 1.1 6L12 17l-5.300 3 1.1-6L3.400 9.800l6-.8z"/>'),
};
const money = (n) => `$${n.toFixed(2)}`;
const item = (id) => ITEMS.find((x) => x.id === Number(id));

// ------------------------------------------------------------------- the pages

const STYLE = `
:root{--mat:#17493c;--line:#1f5b4b;--thick:#2b6c5a;--chalk:#f3f7f1;--dim:#a9c9bd;--tape:#f6d32d;--ink:#17231f;--pin:#ff5a3d}
*{box-sizing:border-box}
body{margin:0;color:var(--chalk);font:16px/1.45 "Avenir Next",Futura,"Century Gothic","Segoe UI",sans-serif;background-color:var(--mat);background-image:linear-gradient(var(--thick) 2px,transparent 2px),linear-gradient(90deg,var(--thick) 2px,transparent 2px),linear-gradient(var(--line) 1px,transparent 1px),linear-gradient(90deg,var(--line) 1px,transparent 1px);background-size:120px 120px,120px 120px,24px 24px,24px 24px}
a{color:inherit}
header{background:var(--tape);color:var(--ink);display:flex;align-items:center;gap:28px;padding:16px 32px 26px;background-image:repeating-linear-gradient(90deg,var(--ink) 0 2px,transparent 2px 60px),repeating-linear-gradient(90deg,var(--ink) 0 1px,transparent 1px 12px);background-size:100% 14px,100% 8px;background-repeat:no-repeat;background-position:0 100%;box-shadow:0 6px 0 #0003}
header a{text-decoration:none;font-weight:600;display:flex;align-items:center;gap:6px}
header .name{font-size:27px;font-weight:800;letter-spacing:-.5px;margin-right:auto}
header b{background:var(--pin);color:#fff;border-radius:99px;min-width:22px;text-align:center;font-size:13px;padding:1px 6px}
main{max-width:1080px;margin:0 auto;padding:36px 32px 80px}
h1{font-size:44px;line-height:1.05;letter-spacing:-1px;margin:0 0 22px;font-weight:800}
h2{font-size:22px;margin:32px 0 12px}
.bar{display:flex;gap:14px;align-items:center;margin-bottom:30px;flex-wrap:wrap}
.dot{width:32px;height:32px;border-radius:50%;border:3px solid #0004;cursor:pointer}.dot.on{outline:3px solid var(--tape);outline-offset:2px}
.drop{position:relative;margin-left:auto;cursor:pointer;background:#0f372d;border-radius:6px;padding:9px 14px;min-width:170px}.drop .list{display:none;position:absolute;left:0;right:0;top:calc(100% + 4px);background:var(--chalk);color:var(--ink);border-radius:6px;overflow:hidden;z-index:5}.drop.open .list{display:block}.list div{padding:9px 14px}.list div:hover{background:var(--tape)}
.grid{display:grid;grid-template-columns:repeat(3,1fr);gap:40px 28px}
.card{position:relative}.card>svg,.big>svg{width:100%;height:auto;filter:drop-shadow(5px 7px 0 #0004)}.card h3{margin:10px 0 0;font-size:19px}.card h3 a{text-decoration:none}.card p{margin:0;color:var(--dim)}
.tools{display:flex;gap:8px;margin-top:10px}
.ib{width:42px;height:42px;border-radius:8px;border:0;background:#0f372d;color:var(--chalk);display:grid;place-items:center;cursor:pointer}.ib:hover{background:#0b2b23}.ib.on{background:var(--pin)}.ib.on svg{fill:currentColor}
.go{border:0;border-radius:8px;background:var(--pin);color:#2a0a03;font:inherit;font-weight:700;padding:12px 22px;cursor:pointer}
.chip{padding:8px 14px;border-radius:8px;background:#0f372d;cursor:pointer}.chip.on{background:var(--tape);color:var(--ink);font-weight:700}.chip.no{opacity:.35;cursor:default}
.two{display:grid;grid-template-columns:1fr 1.2fr;gap:56px}
.row{display:flex;align-items:center;gap:16px;padding:14px 0;border-bottom:2px dashed var(--thick);position:relative}.row>svg{width:64px;height:64px;flex:none}.row .grow{flex:1}.row .gone{display:none}.row:hover .gone{display:grid}
.step{display:flex;align-items:center;gap:4px}.step span{min-width:28px;text-align:center;font-weight:700}
.sw{width:52px;height:30px;border-radius:99px;background:#0b2b23;position:relative;cursor:pointer;flex:none}.sw::after{content:"";position:absolute;left:4px;top:4px;width:22px;height:22px;border-radius:50%;background:var(--dim)}.sw.on{background:var(--tape)}.sw.on::after{left:26px;background:var(--ink)}
input{font:inherit;padding:11px 12px;border-radius:8px;border:0;background:var(--chalk);color:var(--ink)}
table{border-collapse:separate;border-spacing:5px}td,th{width:48px;height:42px;text-align:center}th{color:var(--dim);font-weight:500}td.day{background:#0f372d;border-radius:6px;cursor:pointer}td.off{color:#5d8a7b}td.sel{background:var(--tape);color:var(--ink);font-weight:800}
.stars{display:flex}.stars svg{width:30px;height:30px;cursor:pointer;color:var(--tape)}.stars svg.full{fill:currentColor}
.tabs{display:flex;gap:22px;border-bottom:2px dashed var(--thick);margin-top:28px}.tabs div{padding:8px 0;cursor:pointer;color:var(--dim)}.tabs .on{color:var(--chalk);font-weight:700;box-shadow:0 3px 0 var(--tape)}
.menu{position:absolute;right:0;top:58px;background:var(--chalk);color:var(--ink);border-radius:8px;overflow:hidden;z-index:4}.menu div{padding:9px 18px;cursor:pointer}.menu div:hover{background:var(--tape)}
.tag{background:var(--tape);color:var(--ink);border-radius:4px;padding:1px 7px;font-size:13px;font-weight:700}
@media(max-width:760px){.grid{grid-template-columns:1fr 1fr}.two{grid-template-columns:1fr;gap:24px}header{gap:14px;padding:14px 16px 26px;flex-wrap:wrap}main{padding:24px 16px}h1{font-size:34px}}
`;

const pic = (x, color = x.colors[0]) => `<svg viewBox="0 0 120 120">${draw[x.pic](COLORS[color])}</svg>`;
const heart = (x) => `<div class="ib${state.saved.includes(x.id) ? ' on' : ''}" data-do="save" data-id="${x.id}">${ICON.heart}</div>`;

const pages = {
  '/': () => {
    const sorts = { 'New first': () => 0, 'Price, low to high': (a, b) => a.price - b.price, 'Price, high to low': (a, b) => b.price - a.price, 'By name': (a, b) => a.name.localeCompare(b.name) };
    const list = ITEMS.filter((x) => !state.filter || x.colors.includes(state.filter)).sort(sorts[state.sort]);
    return ['Everything for mending', `<h1>Everything for mending</h1>
<div class="bar">${Object.keys(COLORS).map((c) => `<div class="dot${state.filter === c ? ' on' : ''}" style="background:${COLORS[c]}" data-do="filter" data-color="${c}"></div>`).join('')}
<div class="drop" data-do="open"><span>${state.sort}</span><div class="list">${Object.keys(sorts).map((s) => `<div data-do="sort" data-v="${s}">${s}</div>`).join('')}</div></div></div>
<div class="grid">${list.map((x) => `<div class="card">${pic(x, state.filter || x.colors[0])}<h3><a href="/item/${x.id}">${x.name}</a></h3><p>${money(x.price)}</p><div class="tools">${heart(x)}<button class="ib" data-do="add" data-id="${x.id}">${ICON.bag}</button></div></div>`).join('')}</div>`];
  },
  '/item/': (id, q) => {
    const x = item(id);
    if (!x) return null;
    const color = q.get('color') || x.colors[0];
    const size = q.get('size') || x.sizes[0];
    const n = Number(q.get('n')) || 1;
    const tab = q.get('tab') || 'about';
    const stars = state.stars[x.id] || 0;
    return [x.name, `<div class="two"><div class="big">${pic(x, color)}</div><div><h1>${x.name}</h1><p>${money(x.price)}</p>
<div class="bar">${x.colors.map((c) => `<div class="dot${c === color ? ' on' : ''}" style="background:${COLORS[c]}" data-do="pick" data-k="color" data-v="${c}"></div>`).join('')}</div>
<div class="bar">${x.sizes.map((s) => `<span class="chip${s === size ? ' on' : ''}" data-do="pick" data-k="size" data-v="${s}">${s}</span>`).join('')}</div>
<div class="bar"><div class="step"><div class="ib" data-do="pick" data-k="n" data-v="${Math.max(1, n - 1)}">${ICON.minus}</div><span>${n}</span><div class="ib" data-do="pick" data-k="n" data-v="${n + 1}">${ICON.plus}</div></div>
<button class="go" data-do="add" data-id="${x.id}" data-color="${color}" data-size="${size}" data-n="${n}">Add to bag</button>${heart(x)}</div>
<div class="stars">${[1, 2, 3, 4, 5].map((k) => ICON.star.replace('<svg', `<svg data-do="rate" data-id="${x.id}" data-n="${k}"${k <= stars ? ' class="full"' : ''}`)).join('')}</div>
<div class="tabs">${[['about', 'About'], ['care', 'Care'], ['post', 'Delivery']].map(([k, t]) => `<div class="${k === tab ? 'on' : ''}" data-do="pick" data-k="tab" data-v="${k}">${t}</div>`).join('')}</div>
<p>${{ about: x.about, care: x.care, post: 'Two to three days. Free from $20.' }[tab]}</p></div></div>`];
  },
  '/bag': () => {
    const sum = state.bag.reduce((a, l) => a + item(l.id).price * l.n, 0);
    const off = state.voucher ? sum * VOUCHERS[state.voucher] / 100 : 0;
    return ['Your bag', `<h1>Your bag</h1>${state.bag.map((l, k) => `<div class="row">${pic(item(l.id), l.color)}<div class="grow"><b>${item(l.id).name}</b><br>${l.color}, ${l.size}</div>
<div class="step"><div class="ib" data-do="count" data-k="${k}" data-by="-1">${ICON.minus}</div><span>${l.n}</span><div class="ib" data-do="count" data-k="${k}" data-by="1">${ICON.plus}</div></div><span>${money(item(l.id).price * l.n)}</span><div class="ib gone" data-do="drop" data-k="${k}">${ICON.x}</div></div>`).join('') || '<p>Nothing in here yet.</p>'}
<div class="row"><div class="grow">Wrap it as a gift</div><div class="sw${state.gift ? ' on' : ''}" data-do="gift"></div></div>
<div class="row"><div class="grow"><input id="code" placeholder="Code" size="14"> <button class="ib" style="display:inline-grid;vertical-align:middle" data-do="voucher">${ICON.go}</button></div></div>
${off ? `<div class="row"><div class="grow">Voucher ${state.voucher}</div>-${money(off)}</div>` : ''}${state.gift ? '<div class="row"><div class="grow">Gift wrap</div>$2.00</div>' : ''}
<div class="row"><div class="grow"><b>Together</b></div><b>${money(sum - off + (state.gift ? 2 : 0))}</b></div>`];
  },
  '/saved': () => ['Saved for later', `<h1>Saved for later</h1>${state.saved.map((id) => item(id)).map((x) => `<div class="row">${pic(x)}<div class="grow"><a href="/item/${x.id}">${x.name}</a></div>${money(x.price)}<div class="ib on" data-do="save" data-id="${x.id}">${ICON.heart}</div></div>`).join('') || '<p>Nothing saved yet.</p>'}`],
  '/repairs': (_, q) => {
    const month = q.get('month') || TODAY.slice(0, 7);
    const [y, m] = month.split('-').map(Number);
    const first = (new Date(Date.UTC(y, m - 1, 1)).getUTCDay() + 6) % 7;
    const days = new Date(Date.UTC(y, m, 0)).getUTCDate();
    const go = (by) => new Date(Date.UTC(y, m - 1 + by, 1)).toISOString().slice(0, 7);
    const [day, time, kind] = [q.get('day'), q.get('time'), q.get('kind')];
    const cell = (d) => { const iso = `${month}-${String(d).padStart(2, '0')}`; const no = iso < TODAY || TAKEN.has(iso) || new Date(iso).getUTCDay() === 0; return `<td class="day${no ? ' off' : ''}${iso === day ? ' sel' : ''}"${no ? '' : ` data-do="pick" data-k="day" data-v="${iso}"`}>${d}</td>`; };
    const cells = [...Array(first).fill('<td></td>'), ...Array.from({ length: days }, (_x, k) => cell(k + 1))];
    const weeks = [];
    while (cells.length) weeks.push(`<tr>${cells.splice(0, 7).join('')}</tr>`);
    return ['Repairs', `<h1>We mend it for you</h1><div class="two"><div><div class="bar">${svg('<path d="m15 5-7 7 7 7"/>').replace('<svg', `<svg style="cursor:pointer" data-do="pick" data-k="month" data-v="${go(-1)}"`)}<b>${new Date(Date.UTC(y, m - 1, 1)).toLocaleDateString('en-GB', { month: 'long', year: 'numeric', timeZone: 'UTC' })}</b>${svg('<path d="m9 5 7 7-7 7"/>').replace('<svg', `<svg style="cursor:pointer" data-do="pick" data-k="month" data-v="${go(1)}"`)}</div>
<table><tr>${['Mo', 'Tu', 'We', 'Th', 'Fr', 'Sa', 'Su'].map((d) => `<th>${d}</th>`).join('')}</tr>${weeks.join('')}</table></div>
<div><div class="drop" style="margin:0 0 20px" data-do="open"><span>${kind || 'What is broken?'}</span><div class="list">${REPAIRS.map((r) => `<div data-do="pick" data-k="kind" data-v="${r}">${r}</div>`).join('')}</div></div>
<div class="bar">${['09:00', '10:30', '13:00', '15:30'].map((t) => `<span class="chip${t === time ? ' on' : ''}" data-do="pick" data-k="time" data-v="${t}">${t}</span>`).join('')}</div>
<button class="go" data-do="book">Book it</button>${state.bookings.length ? `<h2>Your appointments</h2>${state.bookings.map((b) => `<div class="row"><div class="grow">${b.kind}</div>${new Date(b.day).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' })}, ${b.time}</div>`).join('')}` : ''}</div></div>`];
  },
  '/settings': (_, q) => ['Settings', `<h1>Settings</h1>${[['news', 'News by mail', 'Once a month, never more.'], ['sms', 'Text me when my repair is ready', 'Only about repairs.'], ['dark', 'Darker mat', 'Easier on the eyes at night.']].map(([k, t, d]) => `<div class="row"><div class="grow"><b>${t}</b><br>${d}</div><div class="sw${state.settings[k] ? ' on' : ''}" data-do="set" data-k="${k}"></div></div>`).join('')}
<h2>Language</h2><div class="bar">${['English', 'Deutsch', 'Français'].map((l) => `<span class="chip${l === state.language ? ' on' : ''}" data-do="language" data-v="${l}">${l}</span>`).join('')}</div>
<h2>Addresses</h2>${state.addresses.map((a) => `<div class="row"><div class="grow"><b>${a.name}</b>${a.id === state.main ? ' <span class="tag">first choice</span>' : ''}<br>${a.street}</div><div class="ib" data-do="pick" data-k="menu" data-v="${q.get('menu') === String(a.id) ? '' : a.id}">${ICON.dots}</div>${q.get('menu') === String(a.id) ? `<div class="menu"><div data-do="main" data-id="${a.id}">Make it the first choice</div><div data-do="forget" data-id="${a.id}">Delete</div></div>` : ''}</div>`).join('')}`],
};

// ------------------------------------------------------------- what buttons do

const act = {
  save: ({ id }) => { const n = Number(id); state.saved = state.saved.includes(n) ? state.saved.filter((x) => x !== n) : [...state.saved, n]; },
  add: ({ id, color, size, n }) => { const x = item(id); const l = { id: x.id, color: color || x.colors[0], size: size || x.sizes[0], n: Number(n) || 1 }; const old = state.bag.find((b) => b.id === l.id && b.color === l.color && b.size === l.size); if (old) old.n += l.n; else state.bag.push(l); },
  count: ({ k, by }) => { const l = state.bag[k]; l.n += Number(by); if (l.n < 1) state.bag.splice(k, 1); },
  drop: ({ k }) => { state.bag.splice(k, 1); }, gift: () => { state.gift = !state.gift; },
  voucher: ({ code }) => { const c = String(code || '').trim().toUpperCase(); state.voucher = VOUCHERS[c] ? c : ''; },
  filter: ({ color }) => { state.filter = state.filter === color ? '' : color; }, sort: ({ v }) => { state.sort = v; }, rate: ({ id, n }) => { state.stars[id] = Number(n); },
  set: ({ k }) => { state.settings[k] = !state.settings[k]; }, language: ({ v }) => { state.language = v; }, main: ({ id }) => { state.main = Number(id); }, forget: ({ id }) => { state.addresses = state.addresses.filter((a) => a.id !== Number(id)); },
  book: ({ q }) => { const p = new URLSearchParams(q); if (p.get('day') && p.get('time') && p.get('kind')) state.bookings.push({ day: p.get('day'), time: p.get('time'), kind: p.get('kind') }); },
};

/* c8 ignore start: runs in the browser */
function client() {
  const show = async (r) => { const d = await r.json(); document.querySelector('main').innerHTML = d.main; document.querySelector('header b').textContent = d.count; };
  document.addEventListener('click', async (e) => {
    const b = e.target.closest('[data-do]');
    const open = document.querySelector('.drop.open');
    if (open && (!b || b.dataset.do !== 'open')) open.classList.remove('open');
    if (!b) return;
    const { do: what, ...data } = b.dataset;
    if (what === 'open') { b.classList.toggle('open'); return; }
    if (what === 'pick') { const u = new URL(location.href); u.searchParams.set(data.k, data.v); history.replaceState(null, '', u); } else if (what === 'main' || what === 'forget') { const u = new URL(location.href); u.searchParams.delete('menu'); history.replaceState(null, '', u); }
    await show(await fetch(`/do/${what}?${new URLSearchParams({ at: location.pathname, q: location.search })}`, { method: 'POST', body: JSON.stringify({ ...data, code: document.querySelector('#code')?.value }) }));
  });
}
/* c8 ignore stop */

function render(path, q) {
  const [, id] = /^\/item\/(\d+)$/.exec(path) || [];
  return id ? pages['/item/'](id, q) : path !== '/item/' && pages[path] ? pages[path]('', q) : null;
}
const count = () => String(state.bag.reduce((a, l) => a + l.n, 0));

export const server = createServer(async (req, res) => {
  const u = new URL(req.url, 'http://x');
  if (req.method === 'POST' && u.pathname.startsWith('/do/')) {
    let body = '';
    for await (const c of req) body += c;
    const q = u.searchParams.get('q') || '';
    act[u.pathname.slice(4)]?.({ ...JSON.parse(body || '{}'), q });
    const out = render(u.searchParams.get('at') || '/', new URLSearchParams(q));
    res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify({ main: out?.[1] || '', count: count() }));
    return;
  }
  if (u.pathname === '/state.json') { res.writeHead(200, { 'content-type': 'application/json' }).end(JSON.stringify(state)); return; }
  const out = render(u.pathname, u.searchParams);
  if (!out) { res.writeHead(404, { 'content-type': 'text/html; charset=utf-8' }).end('<!doctype html><title>Not found</title><h1>There is no such page.</h1><a href="/">Back to the shop</a>'); return; }
  res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' }).end(`<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width"><title>${out[0]} | Loose Ends</title><style>${STYLE}</style></head><body>
<header><a class="name" href="/">Loose Ends</a><a href="/">Shop</a><a href="/repairs">Repairs</a><a href="/saved">${ICON.heart}</a><a href="/settings">${ICON.gear}</a><a href="/bag">${ICON.bag}<b>${count()}</b></a></header><main>${out[1]}</main><script>(${client})()</script></body></html>`);
});

server.listen(PORT, '127.0.0.1', () => console.log(`Loose Ends is open: http://127.0.0.1:${server.address().port}`));
