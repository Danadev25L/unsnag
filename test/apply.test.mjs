/** Fixes written into HTML files. */
import assert from 'node:assert/strict';
import { mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { apply, lasting, put, tags } from '../src/apply.js';
import { browser } from './site.mjs';

test('all start tags are found, and nothing that only looks like one', () => {
  const html = `<!DOCTYPE html><!-- <b class="no"> --><HTML lang=en><head><script>if (a<b) "<i>"</script><style>a>b{}</style><title><u></title></head>
<body data-x='a > b'><img src=a.png alt/><input disabled value = "1 < 2" ><p
 class="x">1 < 2 <br/></P><textarea><s></textarea><a href=/x/>go</a><button>`;
  const all = tags(html);
  assert.deepEqual(all.map((t) => t.name), ['html', 'head', 'script', 'style', 'title', 'body', 'img', 'input', 'p', 'br', 'textarea', 'a', 'button']);
  assert.deepEqual(all.find((t) => t.name === 'input').attrs.map((a) => html.slice(a.from, a.to)), ['disabled', 'value = "1 < 2"']);
  assert.equal(put(html, [{ at: all.find((t) => t.name === 'img').from, attr: 'alt', now: 'A "big" <cat> & co' }]).match(/<img .*?\/>/)[0], '<img src=a.png alt="A &quot;big&quot; &lt;cat> &amp; co"/>');
  assert.match(put(html, [{ at: all.at(-1).from, attr: 'aria-label', now: 'Close' }]), /<button aria-label="Close">$/);
  assert.match(put(html, [{ at: all.at(-2).from, attr: 'role', now: 'button' }]), /<a href=\/x\/ role="button">go/);
});

test('only what is always true can be written down', () => {
  assert.ok(lasting({ find: 'a', set: { role: 'button', 'aria-label': 'Add {text:h3} ({index} of {count})' } }));
  assert.ok(!lasting({ find: 'a', set: { role: 'checkbox', 'aria-checked': '{is:.on}' } }));
  assert.ok(!lasting({ find: 'a', set: { 'aria-label': '{is:.on?Stop:Start}' } }));
});

test('the names go into exactly the right tags, and no other character changes', async () => {
  const dir = await mkdtemp(join(tmpdir(), 'unsnag-test-'));
  await mkdir(join(dir, 'shop'));
  await mkdir(join(dir, 'node_modules'));
  const card = (name) => `\t<div class=card>\r\n\t\t<h3>${name}</h3><button class="ib"\tdata-id=1 ><svg><path d="M0 0"/></svg></button><img src="${name}.png" alt="">\r\n\t</div>\r\n`;
  const shop = `\ufeff<!doctype html>\r\n<HTML><head><meta charset=utf-8><title>Shop</title><script>document.addEventListener('DOMContentLoaded', () => { document.body.innerHTML = 'gone' })</script></head>\r\n<body>\r\n<table><tr><td class="day">1</td></tr></table>\r\n${card('Käse & Brot')}${card('Tee')}<div class="sw"></div></body></HTML>\r\n`;
  await writeFile(join(dir, 'shop', 'index.html'), shop);
  await writeFile(join(dir, 'about.html'), '<title>About</title><button class="ib"></button>');
  await writeFile(join(dir, 'old.html'), Buffer.from('<title>Gr\u00fc\u00dfe</title><button class="ib"></button>', 'latin1'));
  await writeFile(join(dir, 'node_modules', 'x.html'), '<button class="ib"></button>');
  const fixes = [
    { page: '/shop/', find: '.card .ib', set: { 'aria-label': 'Add {text:h3} to the cart' } },
    { page: '/shop/', find: '.card img', set: { alt: '{text:h3}' } },
    { page: '/shop/', find: '.day', set: { role: 'button' } },
    { page: '/about', find: '.ib', set: { 'aria-label': 'Close "About"' } },
    { find: '.sw', set: { role: 'switch', 'aria-checked': '{is:.on}' } },
    { find: '.nothing', set: { 'aria-label': 'Nothing' } },
  ];
  const b = await browser();
  const plan = await apply(dir, fixes, { browser: b });
  assert.equal(await readFile(join(dir, 'shop', 'index.html'), 'utf8'), shop, 'without write nothing changes');
  assert.deepEqual(plan.files.map((f) => [f.file, f.changes.length]), [['about.html', 1], [join('shop', 'index.html'), 5]]);
  assert.deepEqual(plan.odd, ['old.html']);
  assert.deepEqual(plan.left, [fixes[4]]);
  assert.deepEqual(plan.unused, [fixes[5]]);
  assert.equal(plan.files[1].changes.find((c) => c.attr === 'alt').was, '');
  assert.equal(plan.files[1].changes.find((c) => c.attr === 'role').line, 4);

  await apply(dir, fixes, { browser: b, write: true });
  const now = await readFile(join(dir, 'shop', 'index.html'), 'utf8');
  assert.match(now, /<button class="ib"\tdata-id=1 aria-label="Add Käse &amp; Brot to the cart" ><svg>/);
  assert.match(now, /<img src="Tee.png" alt="Tee">/);
  assert.match(now, /<td class="day" role="button">1<\/td>/);
  assert.equal(now.replace(/ (aria-label|role)="[^"]*"/g, '').replace(/alt="[^"]+"/g, 'alt=""'), shop);
  assert.equal(await readFile(join(dir, 'about.html'), 'utf8'), '<title>About</title><button class="ib" aria-label="Close &quot;About&quot;"></button>');
  // A second time there is nothing left to do.
  assert.deepEqual((await apply(dir, fixes, { browser: b })).files, []);
  await rm(dir, { recursive: true });
});
