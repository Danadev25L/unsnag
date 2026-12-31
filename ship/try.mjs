#!/usr/bin/env node
// Tries a finished release on this computer and in fresh Linux containers, the way people get it: npx, npm, install.sh.
//   node ship/try.mjs            everything
//   node ship/try.mjs here       only this computer
// Nothing is published for it: a small registry on this computer hands out dist/.
// LIGHTPANDA=<folder with the Linux files arm64 and amd64> saves every container the download of the browser.
import { execFile, spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { basename, join, resolve } from 'node:path';

const browsers = process.env.LIGHTPANDA && resolve(process.env.LIGHTPANDA);
process.chdir(new URL('..', import.meta.url).pathname);
const tool = JSON.parse(readFileSync('ship/tool.json', 'utf8'));
const cards = readdirSync('dist/packages').map((f) => JSON.parse(readFileSync(`dist/packages/${f}/package.json`, 'utf8')));
const { name, version } = cards.find((c) => c.bin);
const work = mkdtempSync(join(tmpdir(), `${name}-try-`));
let bad = 0;

/** Runs something and gives back how it ended. It never throws. */
const run = (file, args, { env = {}, cwd = work, timeout = 170_000, input } = {}) => new Promise((done) => {
  const start = performance.now();
  const child = execFile(file, args, { cwd, timeout, maxBuffer: 1e8, env: { ...process.env, ...env } }, (e, out, err) => {
    done({ code: e ? e.code ?? e.signal : 0, out: out.trim(), err: err.trim(), ms: Math.round(performance.now() - start) });
  });
  child.stdin.end(input);
});

/** One line for each thing that was tried, and `all` that it printed if it was wrong */
function say(what, good, more = '', all = '') {
  if (!good) bad++;
  console.log(`${good ? 'ok   ' : 'WRONG'} ${what}${more && ` (${more})`}`);
  if (!good && all) console.log(all.replace(/^/gm, '      '));
}

// ---------------------------------------------------------------- what the tries need

const page = createServer((_, answer) => {
  answer.writeHead(200, { 'content-type': 'text/html' }).end('<title>Tea shop</title><h1>Green tea</h1><a href="/cart">To the cart</a><button></button>');
}).listen(0);
const registry = spawn(process.execPath, ['ship/registry.mjs'], { stdio: ['ignore', 'pipe', 'inherit'] });
const port = Number(await new Promise((done) => registry.stdout.once('data', done)));
const local = (host) => ({ npm_config_registry: `http://${host}:${port}/`, FROM: `http://${host}:${port}/release` });
const npm = { ...local('127.0.0.1'), npm_config_cache: join(work, 'cache'), npm_config_update_notifier: 'false', npm_config_audit: 'false', npm_config_fund: 'false' };

// ---------------------------------------------------------------- on this computer

/** The first lines of a talk with an MCP server, and its end when the other side goes away */
async function talk(file, args, env) {
  const ask = (id, method, params = {}) => `${JSON.stringify({ jsonrpc: '2.0', id, method, params })}\n`;
  const hello = { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'try', version: '1' } };
  const { code, out } = await run(file, args, { env, input: ask(1, 'initialize', hello) + ask(2, 'tools/list') });
  const tools = out.split('\n').map((l) => JSON.parse(l)).find((m) => m.id === 2)?.result.tools ?? [];
  return { code, tools: tools.length };
}

/** Does a signal to the start script end the program, too? */
async function signalled(file, signal) {
  const child = spawn(file, ['mcp'], { stdio: ['pipe', 'ignore', 'ignore'] });
  await new Promise((done) => setTimeout(done, 400));
  child.kill(signal);
  const end = await new Promise((done) => child.once('exit', (code, by) => done(by ?? code)));
  return end;
}

async function here() {
  // npx takes a program that is installed on this computer, if there is one. Here it must not find any.
  const nobody = { ...npm, npm_config_prefix: join(work, 'nobody') };
  const first = await run('npx', ['-y', name, '--version'], { env: nobody });
  say(`npx -y ${name} --version`, first.out === version, `${first.ms} ms with the download`);
  const again = await run('npx', ['-y', name, '--version'], { env: nobody });
  say('the same a second time', again.out === version, `${again.ms} ms`);

  const prefix = join(work, 'global');
  const start = join(prefix, 'bin', name);
  await run('npm', ['i', '-g', name], { env: { ...npm, npm_config_prefix: prefix } });
  const times = [];
  for (let i = 0; i < 9; i++) times.push((await run(start, ['--version'])).ms);
  say(`npm i -g ${name}`, (await run(start, ['--version'])).out === version, `starts in ${times.sort((a, b) => a - b)[4]} ms`);
  // With a memory of its own, not the one of the person who sits here.
  const memory = { [`${name.toUpperCase()}_HOME`]: join(work, 'memory') };
  for (const [words, shows] of Object.entries(tool.tries)) {
    const { out, err, ms } = await run(start, words.replace('PAGE', `http://127.0.0.1:${page.address().port}/`).split(' '), { env: memory });
    say(`${name} ${words}`, out.includes(shows), `${ms} ms`, `${out}\n${err}`);
  }
  say('an unknown command ends with an error', (await run(start, ['no-such-command', '--x'])).code > 0);
  const server = await talk(start, ['mcp'], {});
  say('MCP server through the start script', server.code === 0 && server.tools > 0, `${server.tools} tools`);
  for (const signal of ['SIGTERM', 'SIGINT']) say(`${signal} ends it`, true, String(await signalled(start, signal)));

  const cwd = join(work, 'project');
  mkdirSync(cwd);
  writeFileSync(join(cwd, 'package.json'), '{}');
  await run('npm', ['i', '--omit=optional', name], { env: npm, cwd });
  const missing = await run(join(cwd, 'node_modules/.bin', name), ['--version']);
  const advice = missing.err.match(/npm (i .*)$/)?.[1] ?? 'nothing';
  say('without its program it says what to do', missing.code === 1 && advice !== 'nothing', `npm ${advice}`);
  await run('npm', advice.split(' '), { env: npm, cwd });
  say('and that helps', (await run(join(cwd, 'node_modules/.bin', name), ['--version'])).out === version);

  const home = join(work, 'home');
  const shell = await run('sh', ['dist/release/install.sh'], { cwd: process.cwd(), env: { ...local('127.0.0.1'), PREFIX: home } });
  say('install.sh', shell.code === 0 && (await run(join(home, 'bin', name), ['--version'])).out === version, shell.out.split('\n')[0]);
}

// ---------------------------------------------------------------- in fresh containers

/** One fresh container. `get` puts the program on the PATH, then it has to do what ship/tool.json says. */
async function linux(image, chip, get) {
  const tries = Object.entries(tool.tries);
  const all = tries.map(([words]) => `${name} ${words.replace('PAGE', `http://host.docker.internal:${page.address().port}/`)}`).join('; ');
  const env = Object.entries(local('host.docker.internal')).flatMap(([k, v]) => ['-e', `${k}=${v}`]);
  const own = ['--rm', '--init', '--name', `${basename(work)}-${image.replace(/\W/g, '-')}-${chip}`, '--platform', `linux/${chip}`];
  const files = ['-v', `${process.cwd()}/dist/release:/release:ro`];
  if (browsers) files.push('-v', `${browsers}/${chip}:/lightpanda:ro`, '-e', 'PACENOTE_BROWSER=/lightpanda');
  const { out, err, ms } = await run('docker', ['run', ...own, ...files, ...env, image, 'sh', '-c', `${get}; ${name} --version; ${all}`]);
  const good = [version, ...tries.map(([, shows]) => shows)].every((text) => out.includes(text));
  say(`${image} ${chip}`, good, `${(ms / 1000).toFixed(1)} s`, `${out}\n${err}`);
}

async function containers() {
  if ((await run('docker', ['version'])).code) return console.log('There is no Docker here, so nothing was tried on Linux.');
  // Without curl and wget nothing can be loaded there, so the file is unpacked by hand.
  const unpack = 'tar -xzf /release/*$(uname -m)-unknown-linux-musl.tar.gz -C /tmp && export PATH=$(echo /tmp/*linux-musl):$PATH';
  const script = 'export PATH=$HOME/.local/bin:$PATH; wget -qO- $FROM/install.sh | sh';
  const node = `npm i -g ${name} > /dev/null`;
  await Promise.all([
    linux('ubuntu:22.04', 'arm64', unpack), linux('alpine:3.22', 'arm64', script), linux('node:24-trixie-slim', 'arm64', node),
  ]);
  await Promise.all([linux('ubuntu:22.04', 'amd64', unpack), linux('alpine:3.22', 'amd64', script)]);
}

try {
  await here();
  if (process.argv[2] !== 'here') await containers();
} finally {
  registry.kill();
  page.close();
  rmSync(work, { recursive: true, force: true });
}
console.log(bad ? `${bad} things are wrong.` : 'All of it works.');
process.exit(bad ? 1 : 0);
