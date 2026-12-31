/** An AI writes the tasks, and every one of them is tried out before it counts. The AIs follow a script. */
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { complete } from '../src/config.js';
import { draft, written } from '../src/init.js';
import { browser, page, scripted, site } from './site.mjs';

const DEMO = fileURLToPath(new URL('../demo', import.meta.url));
/** As the AI has to write it: every part is there, most of them are empty. */
const task = (name, goal, start, done) => ({ name, goal, start, done: { at: '', text: [], not: [], url: '', answer: '', js: '', ...done } });

/** A visitor that goes by the names that Pacenote gives. `ways`: [part of the task, name to press, answer][] */
const solver = (model, ways) => scripted(({ text }) => {
  const goal = /^TASK: (.*)/m.exec(text)[1];
  const [, press, answer] = ways.find(([part]) => goal.includes(part)) || [];
  if (!press) return 'fail I do not know how';
  if (/^1\. /m.test(text)) return `done ${answer || 'It is done.'}`;
  const now = text.slice(text.lastIndexOf('\nPAGE:'));
  return `click ${new RegExp(`\\[(\\d+)\\][^\\[\\n]*${press}`).exec(now)[1]}`;
}, model);
/** The strong AI plans, and also helps when the quick one gives up. */
const planner = (plans, ways) => {
  const help = solver('fixer', ways);
  const asked = [];
  return { model: 'fixer', asked, ask: (q) => { if (!q.system.startsWith('You plan')) return help.ask(q); asked.push(q.text); return scripted(() => ({ tasks: plans[asked.length - 1] || [] })).ask(q); } };
};

test('only what was really done once becomes a task', async () => {
  const WAYS = [['wrapped', 'gift switch'], ['newsletter', 'news switch'], ['wash', 'Care', 'At 40 degrees, inside out.'], ['shirt buttons', '\\(save\\?'], ['German', 'Deutsch']];
  const quick = solver('visitor', WAYS);
  const strong = planner([
    [
      task('gift', 'Have my things wrapped as a gift.', '/bag', { text: ['Gift wrap'] }),
      task('gift', 'The same name once more.', '/bag', { text: ['Gift wrap'] }),
      task('news', 'Stop the newsletter.', '/settings', { js: '!document.querySelector("[data-k=news]").classList.contains("on")' }),
      task('care', 'How do I wash the iron-on patch?', '/item/6', { answer: '40' }),
      task('language', 'Show me everything in German.', '/settings', { text: ['Settings'] }),
      task('save', 'Save the shirt buttons for later.', '/item/2', { at: '/saved', text: ['A pack of shirt buttons'] }),
      task('dark', 'Make the mat darker, it hurts my eyes.', '/settings', { at: '/settings', js: 'document.querySelector("[data-k=dark]").classList.contains("on")' }),
      task('blog', 'Read the blog.', '/blog', { url: '/blog/1' }),
      task('dream', 'Dream about wool.', '/', {}),
    ],
    [
      task('language', 'Show me everything in German.', '/settings', { js: '[...document.querySelectorAll(".chip.on")].some((c) => c.textContent === "Deutsch")' }),
      task('save', 'Save the shirt buttons for later.', '/item/2', { at: '/saved', text: ['Shirt buttons', 'Silk thread'] }),
      task('news', 'Something that is there already.', '/', { text: ['x'] }),
    ],
  ], [['darker', 'dark switch']]);
  const events = [];
  const config = complete({ serve: 'node shop.mjs --port {port}', model: 'visitor', fixer: 'fixer', parallel: 8, tasks: [{ name: 'tape', goal: 'I need four rolls of hem tape.', done: { js: 'false' } }] }, { dir: DEMO });
  const r = await draft(config, { make: (name) => ({ visitor: quick, fixer: strong })[name], browser: await browser(), on: (what, d) => events.push([what, d]), count: 9 });

  assert.deepEqual(r.tasks, [
    { name: 'gift', start: '/bag', goal: 'Have my things wrapped as a gift.', done: { text: 'Gift wrap' } },
    { name: 'news', start: '/settings', goal: 'Stop the newsletter.', done: { js: '!document.querySelector("[data-k=news]").classList.contains("on")' } },
    // With six or more, every third one is kept back from the fixer.
    { name: 'care', hold: true, start: '/item/6', goal: 'How do I wash the iron-on patch?', done: { answer: '40' } },
    { name: 'dark', start: '/settings', goal: 'Make the mat darker, it hurts my eyes.', done: { at: '/settings', js: 'document.querySelector("[data-k=dark]").classList.contains("on")' } },
    { name: 'language', start: '/settings', goal: 'Show me everything in German.', done: { js: '[...document.querySelectorAll(".chip.on")].some((c) => c.textContent === "Deutsch")' } },
    { name: 'save', hold: true, start: '/item/2', goal: 'Save the shirt buttons for later.', done: { at: '/saved', text: ['Shirt buttons', 'Silk thread'] } },
  ]);
  assert.deepEqual(r.dropped.map((d) => [d.task.name, d.why]), [['blog', '/blog cannot be opened (404)'], ['dream', 'there is no check']]);
  assert.ok(r.pages.includes('/bag') && r.pages.includes('/settings') && r.pages.includes('/item/1'), r.pages.join());
  assert.ok(r.spent.calls > 12 && r.spent.cost > 0.01, JSON.stringify(r.spent));

  // What the planner was told: the pages, how the site writes down what is on, and what went wrong with what really happened.
  const [first, second] = strong.asked;
  assert.equal(strong.asked.length, 2);
  assert.match(first, /======== \/bag {3}"Your bag \| Loose Ends"/);
  assert.match(first, /<div class="sw on" data-do="set" data-k="news"><\/div>/);
  assert.match(first, /Every task begins with a fresh copy[^]*THESE TASKS EXIST ALREADY\. Write other ones:\n- I need four rolls of hem tape\.\n\nWrite 9 tasks\./);
  assert.match(second, /TASK \{"name":"language"[^\n]*\nWRONG: the check is passed by a page that nobody has touched/);
  assert.match(second, /TASK \{"name":"save"[^\n]*\nWRONG: "A pack of shirt buttons" cannot be read on \/saved\nWHAT AN AGENT DID:\n- clicked [^\n]*save[^\n]*\n[^]*IT ENDED ON \/item\/2\. AFTER THAT ONE CAN READ ON \/saved:\n"""[^]*Silk thread[^]*"""/);
  assert.ok(!/"name":"gift"/.test(second));
  assert.deepEqual(events.map(([w]) => w).filter((w) => w !== 'tried' && w !== 'note'), ['looked', 'drafted', 'drafted']);
  assert.deepEqual(events.filter(([w, d]) => w === 'tried' && d.ok).map(([, d]) => d.task).sort(), ['care', 'dark', 'gift', 'language', 'news', 'save']);
});

test('a site that remembers what visitors do: only tasks that leave nothing behind', async () => {
  let likes = 0;
  const s = await site({
    '/': () => page(`<h1>Boats</h1><p>${likes} people like it</p><button onclick="fetch('/like',{method:'POST'}).then(()=>location.reload())">Like</button><button onclick="document.querySelector('#more').hidden=false">Opening hours</button><p id="more" hidden>From 9 to 17</p>`),
    'POST /like': () => { likes++; return ''; },
  });
  try {
    const ways = [['like', 'Like'], ['open', 'Opening hours', 'From 9 to 17']];
    const strong = planner([[task('like', 'Say that I like it.', '/', { not: ['0 people'] }), task('hours', 'When is it open?', '/', { answer: '/9\\D+17/' })]], ways);
    const notes = [];
    const r = await draft(complete({ site: s.url, model: 'visitor', fixer: 'fixer', parallel: 1, tasks: [] }), { make: (name) => (name === 'fixer' ? strong : solver(name, ways)), browser: await browser(), on: (what, d) => { if (what === 'note') notes.push(d); } });
    assert.deepEqual(r.tasks, [{ name: 'hours', goal: 'When is it open?', done: { answer: '/9\\D+17/' } }]);
    assert.match(r.dropped[0].why, /it worked, but the website keeps it/);
    assert.match(notes.join(), /The site keeps what visitors do/);
    assert.match(strong.asked[0], /All agents use the same copy of the website, one after the other/);
    assert.equal(likes, 1);

    // Somebody else's website: nothing that is hard to undo is pressed, and the planner knows it.
    const live = planner([[task('hours', 'When is it open?', '/', { answer: '17' })]], ways);
    await draft(complete({ site: s.url, model: 'visitor', fixer: 'fixer', tasks: [] }, { live: true }), { make: (name) => (name === 'fixer' ? live : solver(name, ways)), browser: await browser() });
    assert.match(live.asked[0], /This website is in real use\. Only take tasks that change nothing/);
  } finally { await s.close(); }
});

test('the file is written the way a person would write it', () => {
  const tasks = [{ name: 'gift', start: '/bag', goal: 'Wrap "it" up.', done: { text: ['a', 'b'] } }, { name: 'x', hold: true, goal: 'Y?', done: { answer: '/\\d+/' } }];
  const text = written({ $schema: './schema.json', serve: 'npm start' }, tasks);
  assert.equal(text, `{
  "$schema": "./schema.json",
  "serve": "npm start",
  "tasks": [
    { "name": "gift", "start": "/bag", "goal": "Wrap \\"it\\" up.", "done": { "text": ["a", "b"] } },
    { "name": "x", "hold": true, "goal": "Y?", "done": { "answer": "/\\\\d+/" } }
  ]
}
`);
  const back = complete(JSON.parse(text));
  assert.deepEqual(back.tasks.map((t) => [t.name, Boolean(t.hold), t.goal]), [['gift', false, 'Wrap "it" up.'], ['x', true, 'Y?']]);
});
