/** The server for coding agents, spoken to over stdin and stdout like any other program does it. */
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { fakeAI } from './fake.mjs';
import { page, site } from './site.mjs';

const BIN = fileURLToPath(new URL('../bin/unsnag.js', import.meta.url));
let brain;
let dir;
/** What the visitor does, line by line, and what the judge says. */
let script = [];
let verdict = '{"ok":true,"why":"it is there"}';
before(async () => {
  dir = await mkdtemp(join(tmpdir(), 'unsnag-mcp-'));
  brain = await fakeAI((q) => {
    if (q.system.startsWith('You check')) return verdict;
    const line = script.shift();
    return typeof line === 'function' ? line(q.text) : line || 'fail there is no way';
  });
});
after(async () => { await brain.close(); await rm(dir, { recursive: true, force: true }); });

function program({ cwd = dir, env = {} } = {}) {
  const c = spawn(process.execPath, [BIN, 'mcp', '--browser', process.env.TEST_BROWSER || 'lightpanda'], { cwd, stdio: ['pipe', 'pipe', 'inherit'], env: { ...process.env, PACENOTE_HOME: join(dir, 'home'), PACENOTE_BASE_URL: `${brain.url}/v1`, PACENOTE_FAST_MODEL: 'custom:quick', PACENOTE_MODEL: 'custom:strong', ...env } });
  const waiting = new Map();
  const steps = [];
  let id = 0;
  createInterface({ input: c.stdout }).on('line', (l) => { const m = JSON.parse(l); if (m.method) steps.push(m.params.message); else waiting.get(m.id)(m); });
  const ask = (method, params) => new Promise((ok) => { waiting.set(++id, ok); c.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`); });
  return {
    ask, steps,
    async use(name, args) { const { result: r } = await ask('tools/call', { name, arguments: args, _meta: { progressToken: 'x' } }); return { text: r.content[0].text, bad: Boolean(r.isError) }; },
    end: () => new Promise((ok) => { c.on('close', ok); c.stdin.end(); }),
  };
}
const SHOP = page('<h1>Tea</h1><p>Mint tea</p><div class="heart" onclick="document.querySelector(\'p\').textContent = \'Mint tea is saved\'">♥</div><label>Name <input></label>', { style: '.heart{cursor:pointer}' });
/** The number that something has in what the visitor sees. */
const ref = (text, what) => new RegExp(`${what}[^\\n]*\\[ref=(\\d+)\\]`).exec(text)?.[1];

test('says what it is, and offers only what works without an AI if there is none', async () => {
  const p = program();
  const { result } = await p.ask('initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'test', version: '1' } });
  assert.deepEqual([result.serverInfo.name, result.protocolVersion], ['unsnag', '2025-06-18']);
  assert.match(result.instructions, /call `scan`/);
  assert.deepEqual((await p.ask('tools/list')).result.tools.map((t) => t.name), ['scan', 'try_task']);
  assert.match((await p.use('scan', {})).text, /^Something is missing: `site`/);
  assert.equal(await p.end(), 0);
  const alone = program({ env: { PACENOTE_FAST_MODEL: 'openai:none', PACENOTE_MODEL: 'openai:none', OPENAI_API_KEY: '' } });
  assert.deepEqual((await alone.ask('tools/list')).result.tools.map((t) => t.name), ['scan']);
  await alone.end();
});

test('scan says what is unclear and what to write instead, for an address and for a folder', async () => {
  const s = await site({ '/': SHOP });
  const p = program();
  try {
    await mkdir(join(dir, 'files'), { recursive: true });
    await writeFile(join(dir, 'files', 'index.html'), SHOP);
    for (const at of [s.url, join(dir, 'files'), 'files']) {
      const r = await p.use('scan', { site: at });
      assert.equal(r.bad, false, r.text);
      assert.match(r.text, /^1 of 2 things one can click or fill in say what they are, on 1 page: \/\n/);
      assert.match(r.text, /Can be clicked, but nothing says so\. Make it a real <button>.*\n- 1 × div\.heart, on \/: <div class="heart"/);
    }
    await writeFile(join(dir, 'files', 'index.html'), page('<button>Buy</button>'));
    assert.match((await p.use('scan', { site: 'files' })).text, /^Everything one can click or fill in says what it is, all 1 thing on 1 page/);
  } finally { await p.end(); await s.close(); }
});

test('it never starts a command', async () => {
  const to = join(dir, 'project');
  await mkdir(to, { recursive: true });
  await writeFile(join(to, 'package.json'), JSON.stringify({ scripts: { dev: 'touch started && vite' } }));
  const p = program();
  try {
    const a = await p.use('scan', { site: to });
    assert.equal(a.bad, true);
    assert.match(a.text, /has to be started first, it looks like this does it: npm run dev\. Then give its address/);
    const b = await p.use('try_task', { site: `touch ${join(to, 'started')}`, task: 'x' });
    assert.match(b.text, /has to be started first\. Then give its address/);
    await mkdir(join(dir, 'empty'), { recursive: true });
    assert.match((await p.use('scan', { site: 'empty' })).text, /no index\.html.*Start the site and give its address\.$/);
    assert.equal(existsSync(join(to, 'started')), false);
  } finally { await p.end(); }
});

test('try_task shows every step, and why it did not work', async () => {
  const s = await site({ '/': SHOP });
  const p = program();
  try {
    script = [(t) => `click ${ref(t, 'generic') && ref(t.slice(t.indexOf('Mint tea')), 'generic')}`, 'done It is saved'];
    const a = await p.use('try_task', { site: s.url, task: 'Save the mint tea', text: 'Mint tea is saved' });
    assert.equal(a.bad, false, a.text);
    assert.match(a.text, /^It worked\.\n\nTHE AGENT did it in 2 steps\n1\. clicked .*\nIts answer: It is saved\n/);
    assert.match(a.text, /NOT CLEAR on the pages they saw, 1 thing of 2:\n\nCan be clicked/);
    assert.doesNotMatch(a.text, /THE LAST PAGE/);
    assert.match(p.steps.join('\n'), /^clicked /);

    script = ['fail I cannot find a way to save it', 'fail I cannot find a way to save it'];
    const b = await p.use('try_task', { site: s.url, task: 'Save the mint tea', tries: 2 });
    assert.match(b.text, /^It worked for 0 of 2 agents\.\n\nAGENT 1 failed after 1 step: I cannot find a way to save it\n/);
    assert.match(b.text, /THE LAST PAGE, \/, as an agent reads it:\n"""\n[\s\S]*Mint tea/);

    // Without words to look for, another AI looks at the result.
    verdict = '{"ok":false,"why":"nothing is saved"}';
    script = ['done It is saved'];
    assert.match((await p.use('try_task', { site: s.url, task: 'Save the mint tea' })).text, /^It did not work\.\n\nTHE AGENT failed after 1 step: nothing is saved\n/);
    // Words that are there from the start prove nothing.
    const c = await p.use('try_task', { site: s.url, task: 'Save the mint tea', text: 'Mint tea' });
    assert.equal(c.bad, true);
    assert.match(c.text, /can be read before anybody has done anything/);
  } finally { await p.end(); await s.close(); }
});
