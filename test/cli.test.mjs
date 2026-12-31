/** The command as somebody types it, with a stand-in for the AI company. */
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { cp, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { fakeAI } from './fake.mjs';
import { ADD, DEMO, GIFT, goes, HEART, MORE, SAVE, TAPE, WRAP, wrote } from './shop.mjs';
import { page } from './site.mjs';

const BIN = fileURLToPath(new URL('../bin/unsnag.js', import.meta.url));
const BROWSER = process.env.TEST_BROWSER || 'lightpanda';
let brain;
let dir;
let env;
/** What the planner answers. Every test that needs one sets it. */
let plans = [];
before(async () => {
  dir = await mkdtemp(join(tmpdir(), 'unsnag-cli-'));
  brain = await fakeAI((q) => {
    if (q.system.startsWith('You operate')) return /never ends/.test(q.text) ? null : goes(q.text);
    if (q.system.startsWith('You help AI agents')) return JSON.stringify({ drop: [], fixes: [HEART, WRAP, MORE, ADD].map(wrote) });
    if (q.system.startsWith('Names and states')) return JSON.stringify({ wrong: [] });
    if (q.system.startsWith('You plan')) return JSON.stringify({ tasks: plans.shift() || [] });
    throw new Error(`nobody expected this: ${q.system.slice(0, 80)}`);
  });
  env = { ...process.env, PACENOTE_HOME: join(dir, 'home'), PACENOTE_BASE_URL: `${brain.url}/v1`, PACENOTE_FAST_MODEL: 'custom:quick', PACENOTE_MODEL: 'custom:strong', NO_COLOR: '1', GITHUB_STEP_SUMMARY: '', CI: '' };
});
after(async () => { await brain.close(); await rm(dir, { recursive: true, force: true }); });

function start(args, { cwd = dir, more = {} } = {}) {
  const c = spawn(process.execPath, [BIN, ...args], { cwd, env: { ...env, ...more }, stdio: ['ignore', 'pipe', 'pipe'] });
  const r = { out: '', err: '', child: c };
  c.stdout.on('data', (d) => { r.out += d; });
  c.stderr.on('data', (d) => { r.err += d; });
  r.end = new Promise((ok) => { c.on('close', (code, signal) => ok({ ...r, code, signal })); });
  return r;
}
const unsnag = (args, o) => start(args, o).end;
/** A folder of its own, with the shop and an unsnag.json. */
async function shop(name, config = {}) {
  const to = join(dir, name);
  await mkdir(to, { recursive: true });
  await cp(join(DEMO, 'shop.mjs'), join(to, 'shop.mjs'));
  await writeFile(join(to, 'unsnag.json'), JSON.stringify({ serve: 'node shop.mjs --port {port}', browser: BROWSER, tries: 2, rounds: 1, tasks: [SAVE, GIFT, TAPE], ...config }));
  return to;
}
const json = async (...path) => JSON.parse(await readFile(join(...path), 'utf8'));

test('help, version, and clear words for whatever is wrong', async () => {
  const to = join(dir, 'wrong');
  await mkdir(join(to, 'empty'), { recursive: true });
  await writeFile(join(to, 'odd.json'), JSON.stringify({ site: 'http://localhost:1', task: [] }));
  await writeFile(join(to, 'none.json'), JSON.stringify({ site: 'http://localhost:1', tasks: [] }));
  await writeFile(join(to, 'public.json'), JSON.stringify({ site: 'https://example.com', tasks: [GIFT] }));
  await writeFile(join(to, 'some.json'), JSON.stringify({ site: 'http://localhost:1', tasks: [GIFT] }));
  await writeFile(join(to, 'patch.json'), JSON.stringify({ unsnag: 1, fixes: [{ page: '*', find: 'a', set: { onclick: 'x()' } }] }));
  const o = { cwd: to };
  const cases = [
    [['--help'], 0, 'out', /unsnag scan <site>/], [['help'], 0, 'out', /Exit codes: 0 done/], [['--version'], 0, 'out', /^\d+\.\d+\.\d+\n$/],
    [[], 2, 'err', /There is no unsnag\.json here yet\.\n\n {2}unsnag scan <site>/],
    [['--wrong'], 2, 'err', /Unknown option '--wrong'\nSee: unsnag --help/],
    [['scan'], 2, 'err', /Which site\? For example: unsnag scan localhost:3000/],
    [['scn', '-c', 'some.json'], 2, 'err', /There is no command "scn", and no folder with this name/],
    [['-c', 'some.json', '--tries', 'many'], 2, 'err', /--tries needs a whole number from 1 on, not "many"/],
    [['check', '-c', 'some.json', '--min', '120'], 2, 'err', /--min needs a number from 0 to 100/],
    [['-c', 'some.json', '--task', 'moon'], 2, 'err', /No task is called "moon"\. There are: gift/],
    [['-c', 'odd.json'], 2, 'err', /odd\.json: "task" is not known\. Possible are site, serve/],
    [['-c', 'none.json'], 2, 'err', /There are no tasks in none\.json yet/],
    [['-c', 'public.json'], 2, 'err', /example\.com is a public website[^]*add --live/],
    [['-c', 'gone.json'], 2, 'err', /There is no gone\.json/],
    [['build'], 2, 'err', /There is no unsnag\.patch\.json yet/],
    [['build', '--patch', 'patch.json'], 2, 'err', /patch\.json: .*onclick/],
    [['apply'], 2, 'err', /Which folder\?/], [['apply', 'nowhere'], 2, 'err', /There is no folder nowhere/],
    [['serve', '-c', 'some.json'], 2, 'err', /There is no unsnag\.patch\.json yet/],
    [['-c', 'some.json', '--model', 'openai:gpt-6'], 2, 'err', /openai:gpt-6 needs a key in OPENAI_API_KEY/],
  ];
  const got = await Promise.all(cases.map(([args]) => unsnag(args, { ...o, more: { OPENAI_API_KEY: '' } })));
  got.forEach((r, i) => { const [args, code, where, text] = cases[i]; assert.equal(r.code, code, `${args.join(' ')}: ${r.out}${r.err}`); assert.match(r[where], text, args.join(' ')); });

  // Without any AI, it says what to do.
  const alone = { PATH: '/usr/bin:/bin', HOME: join(dir, 'nobody'), XDG_CONFIG_HOME: join(dir, 'nothing'), PACENOTE_FAST_MODEL: '', PACENOTE_MODEL: '', ANTHROPIC_API_KEY: '', ANTHROPIC_AUTH_TOKEN: '', ANTHROPIC_PROFILE: '' };
  const none = await unsnag(['-c', 'some.json'], { ...o, more: alone });
  assert.equal(none.code, 2);
  assert.match(none.err, /This needs an AI\. Sign in with `ant auth login`, or set ANTHROPIC_API_KEY[^]*Without an AI there is: unsnag scan/);
});

test('scan: a first look without an AI', async () => {
  const files = join(dir, 'files');
  await mkdir(files, { recursive: true });
  await writeFile(join(files, 'index.html'), page('<div class="i" onclick="1" style="width:20px;height:20px"></div><button>Send</button><a href="/b.html">More</a>', { style: '.i{cursor:pointer}' }));
  await writeFile(join(files, 'b.html'), page('<button><svg width="9" height="9"></svg></button><a href="/">Back</a>'));
  await writeFile(join(files, 'names.json'), JSON.stringify({ unsnag: 1, fixes: [{ page: '*', find: '.i', set: { role: 'button', 'aria-label': 'Ring the bell' } }, { page: '/b.html', find: 'button', set: { 'aria-label': 'Go' } }] }));
  const seen = brain.seen.length;
  const [a, b, c, d] = await Promise.all([unsnag(['scan', 'files', '-b', BROWSER]), unsnag(['scan', 'files', '--json', '--quiet', '--max', '2', '-b', BROWSER]), unsnag(['scan', 'files', '--max', '1', '-b', BROWSER]), unsnag(['scan', 'files', '--patch', join('files', 'names.json'), '--max', '0', '-b', BROWSER])]);
  assert.deepEqual([a.code, b.code, c.code, d.code], [0, 0, 1, 0], a.err + b.err + c.err + d.err);
  assert.match(a.out, /^3 of 5 things one can click or fill in say what they are \(60 %\)\. The others:/);
  assert.match(a.err, /2 pages, [\d.]+ seconds\. Whether this really stops anybody is what `unsnag init files` finds out/);
  const r = JSON.parse(b.out);
  assert.deepEqual([r.controls, r.clear, r.pages.length, b.err], [5, 3, 2, '']);
  assert.match(d.out, /^All 5 things one can click or fill in say what they are\./);
  assert.equal(brain.seen.length, seen, 'no AI was asked');
});

test('the whole run, looking after it, and what is left in the folder', async () => {
  const to = await shop('whole');
  const summary = join(to, 'summary.md');
  const r = await unsnag([], { cwd: to, more: { GITHUB_STEP_SUMMARY: summary } });
  assert.equal(r.code, 0, r.err);
  assert.match(r.out, /\n0 of 6 tries worked before, 6 of 6 with the fixes\.\nTasks the fixer never saw: 0 of 2 before, 2 of 2 with the fixes\.\n/);
  assert.match(r.out, /unsnag\.patch\.json +4 fixes, to read and to keep\n[^]*<script src="\/unsnag\.js"><\/script>, first in the head/);
  assert.match(r.err, /^3 tasks, 2 tries each\. custom:quick visits, custom:strong writes the fixes\.\nBefore +✕✕✕✕✕✕ 0 of 6, \d+ steps\n/);
  assert.match(r.err, /Round 1 +✓✓✓✓ 4 of 4[^]*After +✓✓✓✓✓✓ 6 of 6[^]*\d+ AI calls/);
  const patch = await json(to, 'unsnag.patch.json');
  assert.equal(patch.fixes.length, 4);
  assert.match(await readFile(join(to, 'unsnag.js'), 'utf8'), /Save \{text:h3\} for later/);
  assert.match(await readFile(join(to, '.unsnag', 'report.html'), 'utf8'), /<html/);
  assert.match(await readFile(summary, 'utf8'), /6 of 6/);

  // Now it is only looked after. One has to be able to trust the exit code.
  const [ok, bare, some, low] = await Promise.all([unsnag(['check', '--json', '--quiet'], { cwd: to }), unsnag(['check', '--bare', '--quiet'], { cwd: to }), unsnag(['check', '-t', 'gift,tape'], { cwd: to }), unsnag(['check', '--bare', '--min', '0', '--quiet', '-t', 'save'], { cwd: to })]);
  assert.deepEqual([ok.code, bare.code, some.code, low.code], [0, 1, 0, 0], ok.err + bare.err + some.err + low.err);
  const said = JSON.parse(ok.out);
  assert.deepEqual([said.ok, said.rate, said.tasks.length, said.stale, ok.err], [true, 1, 3, [], '']);
  assert.match(bare.out, /✕ save {2}.*\(2\/2 when the fixes were made\)\n[^]*\n0 of 3 tasks work with custom:quick\. 3 worked before and do not any more\. `unsnag` looks for new fixes\.\n$/);
  assert.match(some.out, /✓ gift[^]*✓ tape[^]*2 of 2 tasks work/);

  // Only some of the tasks: the fixes for the whole site must not be replaced.
  const text = await readFile(join(to, 'unsnag.patch.json'), 'utf8');
  const part = await unsnag(['--task', 'gift', '--fresh', '--json'], { cwd: to });
  assert.equal(part.code, 0, part.err);
  const j = JSON.parse(part.out);
  assert.ok(j.files.patch.endsWith(join('.unsnag', 'unsnag.patch.json')), JSON.stringify(j.files));
  assert.match(part.err, /the fixes for the whole site stay as they were/);
  assert.equal(await readFile(join(to, 'unsnag.patch.json'), 'utf8'), text);

  // By hand: change the patch, then make the script again.
  patch.fixes = patch.fixes.filter((f) => f.find !== ADD.find);
  await writeFile(join(to, 'unsnag.patch.json'), JSON.stringify(patch));
  const made = await unsnag(['build'], { cwd: to });
  assert.match(made.out, /^unsnag\.js has 3 fixes and [\d.]+ KB/);
  assert.ok(!(await readFile(join(to, 'unsnag.js'), 'utf8')).includes('in the bag'));
});

test('serve shows the site with the fixes, and leaves nothing behind', async () => {
  const to = await shop('served');
  await writeFile(join(to, 'unsnag.patch.json'), JSON.stringify({ unsnag: 1, fixes: [HEART] }));
  const s = start(['serve', '--port', '0'], { cwd: to });
  const wrong = await s.end;
  assert.deepEqual([wrong.code, /--port needs a whole number from 1 to 65535/.test(wrong.err)], [2, true]);
  const r = start(['serve'], { cwd: to });
  for (let i = 0; i < 200 && !r.out.includes('\n'); i++) await new Promise((ok) => setTimeout(ok, 25));
  const url = r.out.trim();
  assert.match(url, /^http:\/\/127\.0\.0\.1:\d+$/, r.err);
  const html = await (await fetch(url)).text();
  assert.match(html.slice(0, 200), /<head><script>\/\*! Made with Unsnag/);
  const own = /This is (http:\S+) with 1 fix/.exec(r.err)[1];
  assert.equal((await fetch(own)).status, 200);
  r.child.kill('SIGINT');
  assert.equal((await r.end).code, 0);
  await assert.rejects(fetch(url));
  await assert.rejects(fetch(own));
});

test('apply shows what it would change, and changes it only when told to', async () => {
  const to = join(dir, 'static');
  await mkdir(join(to, 'out'), { recursive: true });
  const html = page('<button class="s"><svg width="9" height="9"></svg></button>');
  await writeFile(join(to, 'out', 'index.html'), html);
  await writeFile(join(to, 'unsnag.patch.json'), JSON.stringify({ unsnag: 1, fixes: [{ page: '*', find: '.s', set: { 'aria-label': 'Search' } }] }));
  const a = await unsnag(['apply', 'out', '-b', BROWSER], { cwd: to });
  assert.match(a.out, /index\.html\n +1 {2}<button class="s"> +aria-label="Search"\n\n1 change in 1 file\. Nothing is written yet, --write does it\./, a.err);
  assert.equal(await readFile(join(to, 'out', 'index.html'), 'utf8'), html);
  const b = await unsnag(['apply', 'out', '--write', '-b', BROWSER], { cwd: to });
  assert.match(b.out, /all written/);
  assert.equal(await readFile(join(to, 'out', 'index.html'), 'utf8'), html.replace('<button class="s">', '<button class="s" aria-label="Search">'));
});

test('init writes unsnag.json, and keeps what is there', async () => {
  const to = join(dir, 'begun');
  await mkdir(to, { recursive: true });
  await cp(join(DEMO, 'shop.mjs'), join(to, 'shop.mjs'));
  const full = ({ name, goal, start: at = '/', done }) => ({ name, goal, start: at, done: { at: '', text: [], not: [], url: '', answer: '', js: '', ...done, ...(done.text ? { text: [done.text].flat() } : {}) } });
  // The one who tries them out has good eyes, but in here goes only by names. So the names are in the shop.
  const code = await readFile(join(to, 'shop.mjs'), 'utf8');
  await writeFile(join(to, 'shop.mjs'), code.replace('data-do="gift"></div>', 'data-do="gift" role="switch" aria-label="Wrap it as a gift"></div>'));
  plans = [[full(GIFT), full({ ...SAVE, name: 'odd', done: { text: 'Shop' } })], []];
  const a = await unsnag(['init', 'node shop.mjs --port {port}', '--count', '2', '-b', BROWSER], { cwd: to });
  assert.equal(a.code, 0, a.err);
  assert.match(a.out, /^\n1 task in unsnag\.json\. An AI has done each of them once, and the check at the end was right:\n {2}gift {3}Have my things wrapped as a gift\.\n\nLeft out, because nobody could do them or the check was wrong:\n {2}odd: the check is passed by a page that nobody has touched\n/);
  const { $schema, ...made } = await json(to, 'unsnag.json');
  assert.match($schema, /schema\.json$/);
  assert.deepEqual(made, { serve: 'node shop.mjs --port {port}', browser: BROWSER, tasks: [{ name: 'gift', start: '/bag', goal: GIFT.goal, done: GIFT.done }] });

  // Once more: what is there stays, and the planner knows it.
  plans = [[full({ ...GIFT, name: 'wrap' })]];
  const b = await unsnag(['init', '--json', '--quiet', '--tries', '1'], { cwd: to });
  assert.equal(b.code, 0, b.err);
  assert.deepEqual([JSON.parse(b.out).tasks.map((t) => t.name), b.err], [['wrap'], '']);
  const now = await json(to, 'unsnag.json');
  assert.deepEqual([now.tasks.map((t) => t.name), now.tries], [['gift', 'wrap'], 1]);
  assert.match(brain.seen.findLast((q) => q.system.startsWith('You plan')).text, /THESE TASKS EXIST ALREADY\. Write other ones:\n- Have my things wrapped/);
});

test('Ctrl+C ends a run at once and stops every copy of the site', async () => {
  const to = await shop('stopped', { tasks: [{ ...GIFT, goal: 'Wait for something that never ends.' }] });
  await writeFile(join(to, 'marked.mjs'), await readFile(join(to, 'shop.mjs'), 'utf8'));
  await writeFile(join(to, 'unsnag.json'), JSON.stringify({ serve: 'node marked.mjs --port {port}', browser: BROWSER, tasks: [{ ...GIFT, goal: 'Wait for something that never ends.' }] }));
  const seen = brain.seen.length;
  const r = start([], { cwd: to });
  for (let i = 0; i < 400 && brain.seen.length === seen; i++) await new Promise((ok) => setTimeout(ok, 25));
  const t0 = performance.now();
  r.child.kill('SIGINT');
  const { code, err } = await r.end;
  assert.equal(code, 130, err);
  assert.match(err, /Stopping…/);
  assert.ok(performance.now() - t0 < 3000, `${Math.round(performance.now() - t0)} ms`);
  const left = await new Promise((ok) => { const p = spawn('pgrep', ['-f', 'marked.mjs --port'], { stdio: ['ignore', 'pipe', 'ignore'] }); let out = ''; p.stdout.on('data', (d) => { out += d; }); p.on('close', () => ok(out.trim())); });
  assert.equal(left, '');
});
