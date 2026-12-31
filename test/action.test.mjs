/** The GitHub Action, with a repository on this computer and a stand-in for GitHub. */
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { chmod, cp, mkdir, mkdtemp, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { fakeAI } from './fake.mjs';
import { ADD, DEMO, GIFT, goes, HEART, MORE, SAVE, TAPE, WRAP, wrote } from './shop.mjs';

const RUN = fileURLToPath(new URL('../action/run.mjs', import.meta.url));
let brain;
let dir;
let env;
/** What the fixer knows. */
let ideas = [];
before(async () => {
  dir = await mkdtemp(join(tmpdir(), 'unsnag-action-test-'));
  brain = await fakeAI((q) => {
    if (q.system.startsWith('You operate')) return goes(q.text);
    if (q.system.startsWith('You help AI agents')) return JSON.stringify({ drop: [], fixes: ideas.map(wrote) });
    return JSON.stringify({ wrong: [] });
  });
  await Promise.all(['bin', 'tmp'].map((d) => mkdir(join(dir, d))));
  // Writes down what it was asked, and knows no pull request the first time.
  await writeFile(join(dir, 'bin', 'gh'), `#!${process.execPath}\nconst fs = require('node:fs');\nconst log = ${JSON.stringify(join(dir, 'gh.jsonl'))};\nconst a = process.argv.slice(2);\nconst known = fs.existsSync(log) && fs.readFileSync(log, 'utf8').includes('"create"');\nconst body = a.includes('--body-file') ? fs.readFileSync(a[a.indexOf('--body-file') + 1], 'utf8') : '';\nfs.appendFileSync(log, JSON.stringify({ a: a.map((x) => (x.endsWith('body.md') ? 'BODY' : x)), body, token: process.env.GH_TOKEN }) + '\\n');\nif (a[1] === 'list') console.log(known ? '[{"url":"https://github.com/some/shop/pull/7"}]' : '[]');\nif (a[1] === 'create') console.log('https://github.com/some/shop/pull/7');\n`);
  await chmod(join(dir, 'bin', 'gh'), 0o755);
  env = {
    ...process.env, PATH: `${join(dir, 'bin')}${delimiter}${process.env.PATH}`, TMPDIR: join(dir, 'tmp'), RUNNER_TEMP: '', PACENOTE_HOME: join(dir, 'home'), PACENOTE_BASE_URL: `${brain.url}/v1`, PACENOTE_FAST_MODEL: 'custom:quick', PACENOTE_MODEL: 'custom:strong', NO_COLOR: '1',
    GIT_CONFIG_GLOBAL: join(dir, 'gitconfig'), GIT_CONFIG_NOSYSTEM: '1', GITHUB_EVENT_NAME: 'schedule', GITHUB_REF_NAME: 'main', GITHUB_REF_TYPE: 'branch', GITHUB_RUN_ID: '42', GITHUB_SERVER_URL: 'https://github.com', GITHUB_REPOSITORY: 'some/shop',
  };
});
after(async () => { await brain.close(); await rm(dir, { recursive: true, force: true }); });

const git = (cwd, ...a) => execFileSync('git', a, { cwd, encoding: 'utf8', env: { ...env, GIT_AUTHOR_NAME: 'x', GIT_AUTHOR_EMAIL: 'x@example.com', GIT_COMMITTER_NAME: 'x', GIT_COMMITTER_EMAIL: 'x@example.com' }, stdio: ['ignore', 'pipe', 'pipe'] }).trim();
/** A repository with the shop in it, and fixes that worked once. One of them does not fit any more. */
async function repository(name, fixes) {
  const [origin, to] = [join(dir, `${name}.git`), join(dir, name)];
  git(dir, 'init', '--quiet', '--bare', '-b', 'main', origin);
  git(dir, 'init', '--quiet', '-b', 'main', to);
  git(to, 'remote', 'add', 'origin', origin);
  await mkdir(join(to, 'web'));
  await cp(join(DEMO, 'shop.mjs'), join(to, 'web', 'shop.mjs'));
  await writeFile(join(to, 'web', 'unsnag.json'), JSON.stringify({ serve: 'node shop.mjs --port {port}', browser: process.env.TEST_BROWSER || 'lightpanda', tries: 1, rounds: 1, tasks: [SAVE, GIFT, TAPE] }));
  await writeFile(join(to, 'web', 'unsnag.patch.json'), JSON.stringify({ unsnag: 1, proof: { tasks: Object.fromEntries([SAVE, GIFT, TAPE].map((t) => [t.name, ['0/3', '3/3']])) }, fixes }));
  git(to, 'add', '.');
  git(to, 'commit', '--quiet', '-m', 'A shop');
  git(to, 'push', '--quiet', 'origin', 'main');
  await writeFile(join(to, 'other.txt'), 'made by a build, and nobody has asked for it in a pull request');
  return { origin, to };
}
async function action(cwd, inputs, more = {}) {
  const files = { GITHUB_OUTPUT: join(cwd, '..', 'output.txt'), GITHUB_STEP_SUMMARY: join(cwd, '..', 'summary.md') };
  await Promise.all(Object.values(files).map((f) => writeFile(f, '')));
  const c = spawn(process.execPath, [RUN], { cwd, env: { ...env, ...files, UNSNAG_DIRECTORY: 'web', UNSNAG_TOKEN: 'a-token', ...inputs, ...more }, stdio: ['ignore', 'pipe', 'pipe'] });
  let log = '';
  for (const s of [c.stdout, c.stderr]) s.on('data', (d) => { log += d; });
  const code = await new Promise((ok) => { c.on('close', ok); });
  return { code, log, output: await readFile(files.GITHUB_OUTPUT, 'utf8'), summary: await readFile(files.GITHUB_STEP_SUMMARY, 'utf8') };
}
const asked = async () => (await readFile(join(dir, 'gh.jsonl'), 'utf8')).trim().split('\n').map((l) => JSON.parse(l));

test('fix finds out what broke, repairs it, and opens a pull request', async () => {
  const { origin, to } = await repository('shop', [HEART, { ...WRAP, find: '.switch[data-do="gift"]' }, MORE]);
  // On a pull request it only tries.
  const only = await action(to, { UNSNAG_COMMAND: 'fix' }, { GITHUB_EVENT_NAME: 'pull_request' });
  assert.equal(only.code, 1, only.log);
  assert.match(only.log, /On a pull request, fix only checks/);
  assert.match(only.summary, /### Unsnag: 2 of 3 tasks work[^]*\| ❌ \| gift[^]*3\/3 when the fixes were made[^]*1 fix finds nothing any more/);
  assert.equal(only.output, '');

  ideas = [HEART, WRAP, MORE, ADD];
  const r = await action(to, { UNSNAG_COMMAND: 'fix' });
  assert.equal(r.code, 0, r.log);
  assert.match(r.log, /Something does not work any more, so new fixes are looked for/);
  assert.match(r.output, /^report=\S+web\/\.unsnag\npull-request=https:\/\/github\.com\/some\/shop\/pull\/7\n$/);
  assert.match(r.summary, /2 of 3 tasks work[^]*### Unsnag: 0 → 3 of 3 tries work/);
  const [list, create] = await asked();
  assert.deepEqual(list.a.slice(0, 4), ['pr', 'list', '--head', 'unsnag/fixes']);
  assert.deepEqual(create.a, ['pr', 'create', '--head', 'unsnag/fixes', '--base', 'main', '--title', 'New fixes for AI agents', '--body-file', 'BODY']);
  assert.equal(create.token, 'a-token');
  assert.match(create.body, /^3 of 3 tries work with these fixes, 0 without any\.\n\n### Unsnag: 0 → 3 of 3[^]*\[this run\]\(https:\/\/github\.com\/some\/shop\/actions\/runs\/42\)/);

  // Only the two files are in it, and the old fix is gone.
  assert.deepEqual(git(origin, 'diff', '--name-only', 'main', 'unsnag/fixes').split('\n'), ['web/unsnag.js', 'web/unsnag.patch.json']);
  assert.equal(git(origin, 'log', '-1', '--format=%an: %s', 'unsnag/fixes'), 'github-actions[bot]: New fixes for AI agents');
  const patch = JSON.parse(git(origin, 'show', 'unsnag/fixes:web/unsnag.patch.json'));
  assert.deepEqual(patch.fixes.map((f) => f.find).sort(), [HEART, WRAP, MORE, ADD].map((f) => f.find).sort());
  assert.deepEqual(patch.proof.tasks.gift, ['0/1', '1/1']);

  // Nobody has merged it yet, and it is found out once more: the same pull request, up to date.
  git(to, 'switch', '--quiet', 'main');
  const again = await action(to, { UNSNAG_COMMAND: 'fix' });
  assert.equal(again.code, 0, again.log);
  assert.match(again.log, /pull\/7 is up to date/);
  assert.deepEqual((await asked()).at(-1).a, ['pr', 'edit', 'https://github.com/some/shop/pull/7', '--body-file', 'BODY']);

  // Merged: everything works, so there is nothing to do.
  git(to, 'switch', '--quiet', 'unsnag/fixes');
  const n = (await asked()).length;
  const fine = await action(to, { UNSNAG_COMMAND: 'fix' });
  assert.deepEqual([fine.code, fine.output, (await asked()).length], [0, '', n], fine.log);
  assert.match(fine.summary, /3 of 3 tasks work/);
  assert.deepEqual((await readdir(join(dir, 'tmp'))).filter((f) => f.startsWith('unsnag')), []);
});

test('what cannot be repaired is said, and not forgotten next time', async () => {
  const { to } = await repository('sad', [HEART, MORE]);
  ideas = [HEART, MORE, ADD];
  const r = await action(to, { UNSNAG_COMMAND: 'fix' });
  assert.equal(r.code, 1, r.log);
  assert.match(r.log, /Still not working: gift/);
  const patch = JSON.parse(await readFile(join(to, 'web', 'unsnag.patch.json'), 'utf8'));
  assert.deepEqual([patch.proof.tasks.gift, patch.proof.lost], [['0/1', '0/1'], { gift: '3/3' }]);
  const next = await action(to, { UNSNAG_COMMAND: 'check' });
  assert.equal(next.code, 1, next.log);
  assert.match(next.summary, /❌ \| gift[^]*3\/3 when the fixes were made/);
});

test('scan needs no AI, options are passed on, and wrong inputs are named', async () => {
  const to = join(dir, 'files');
  await mkdir(join(to, 'web'), { recursive: true });
  await writeFile(join(to, 'web', 'index.html'), '<!doctype html><title>x</title><button><svg width="9" height="9"></svg></button><button>Send</button><b id="z">```</pre></b>');
  await writeFile(join(to, 'web', 'unsnag.json'), JSON.stringify({ folder: '.', browser: process.env.TEST_BROWSER || 'lightpanda' }));
  const seen = brain.seen.length;
  const [a, b, c, d] = [await action(to, { UNSNAG_COMMAND: 'scan', UNSNAG_ARGS: '--max 0' }), await action(to, { UNSNAG_COMMAND: 'scan', UNSNAG_ARGS: '--max "1"' }), await action(to, { UNSNAG_COMMAND: 'serve' }), await action(to, { UNSNAG_DIRECTORY: 'nowhere' })];
  assert.deepEqual([a.code, b.code, c.code, d.code], [1, 0, 2, 2], a.log + b.log + c.log + d.log);
  assert.match(a.summary, /^### Unsnag: 1 of 2 things say what they are\n\n<pre>1 of 2 things one can click[^]*&lt;button&gt;[^]*<\/pre>\n$/);
  assert.match(c.log, /::error title=Unsnag::"command" can be check, fix, scan, not "serve"\./);
  assert.match(d.log, /There is no folder nowhere/);
  assert.equal(brain.seen.length, seen);
});
