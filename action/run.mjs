/** What the GitHub Action does: it runs Unsnag, and puts new fixes into a pull request. */
import { execFileSync, spawn } from 'node:child_process';
import { appendFileSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const { env } = process;
const BIN = fileURLToPath(new URL('../bin/unsnag.js', import.meta.url));
const COMMANDS = { check: ['check'], fix: ['check', '--fix'], scan: ['scan'] };
const TITLE = 'New fixes for AI agents';

const output = (name, value) => { if (env.GITHUB_OUTPUT) appendFileSync(env.GITHUB_OUTPUT, `${name}=${value}\n`); };
const end = (text, code = 2) => { console.log(`::error title=Unsnag::${text.replace(/%/g, '%25').replace(/\r?\n/g, '%0A')}`); process.exit(code); };

if (Number(process.versions.node.split('.')[0]) < 22) end(`Unsnag needs Node.js 22 or newer, this is ${process.versions.node}. Add actions/setup-node before it.`);
const cwd = resolve(env.UNSNAG_DIRECTORY || '.');
if (!existsSync(cwd)) end(`There is no folder ${env.UNSNAG_DIRECTORY}.`);
let command = (env.UNSNAG_COMMAND || 'check').trim();
if (!Object.hasOwn(COMMANDS, command)) end(`"command" can be ${Object.keys(COMMANDS).join(', ')}, not "${command}".`);
// A pull request has a branch of its own already.
if (command === 'fix' && /^pull_request/.test(env.GITHUB_EVENT_NAME || '')) { console.log('On a pull request, fix only checks.'); command = 'check'; }

/** Options as somebody would type them, without a shell. */
const words = (text) => [...(text || '').matchAll(/"([^"]*)"|'([^']*)'|(\S+)/g)].map((m) => m[1] ?? m[2] ?? m[3]);
const args = [BIN, ...COMMANDS[command], ...words(env.UNSNAG_ARGS), '--json'];

// GitHub empties its own folder for temporary files after every job.
const folder = mkdtempSync(join(env.RUNNER_TEMP || tmpdir(), 'unsnag-action-'));
if (!env.RUNNER_TEMP) process.once('exit', () => rmSync(folder, { recursive: true, force: true }));
const summary = join(folder, 'summary.md');
writeFileSync(summary, '');
const { UNSNAG_TOKEN, UNSNAG_ANTHROPIC_API_KEY, ...rest } = env;
// The website under test is started by Unsnag. It has no business with the token or with the key.
const child = spawn(process.execPath, args, { cwd, stdio: ['ignore', 'pipe', 'inherit'], env: { ...rest, GITHUB_STEP_SUMMARY: summary, ...(UNSNAG_ANTHROPIC_API_KEY ? { ANTHROPIC_API_KEY: UNSNAG_ANTHROPIC_API_KEY, UNSNAG_KEEPS: 'ANTHROPIC_API_KEY' } : {}) } });
let out = '';
child.stdout.on('data', (d) => { out += d; });
for (const s of ['SIGINT', 'SIGTERM']) process.on(s, () => child.kill(s));
const code = await new Promise((ok) => { child.on('close', (c, signal) => ok(signal ? 130 : c)); });

const text = readFileSync(summary, 'utf8').trim();
/** For the log, which shows everything as it is. */
const plain = (md) => md.replace(/<\/?pre>/g, '').replace(/&(lt|gt|quot|#39|amp);/g, (_, c) => ({ lt: '<', gt: '>', quot: '"', '#39': "'", amp: '&' })[c]);
if (text) { console.log(`\n${plain(text)}`); if (env.GITHUB_STEP_SUMMARY) appendFileSync(env.GITHUB_STEP_SUMMARY, `${text}\n`); }
let r = {};
try { r = JSON.parse(out); } catch { /* It could not be done. The reason is in the log. */ }
if (code > 1) process.exit(code);
if (r.fixed) output('report', dirname(r.fixed.files.report));
if (r.fixed?.changed) output('pull-request', propose(r.fixed));
process.exit(code);

/** Pushes the new fixes to a branch and opens a pull request, or brings the open one up to date. */
function propose({ files, before, after, still }) {
  const git = (...a) => execFileSync('git', a, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] }).trim();
  const gh = (...a) => execFileSync('gh', a, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'], env: { ...rest, GH_TOKEN: UNSNAG_TOKEN || rest.GH_TOKEN || '' } }).trim();
  const branch = env.UNSNAG_BRANCH || 'unsnag/fixes';
  const base = env.GITHUB_REF_TYPE === 'tag' || !env.GITHUB_REF_NAME ? git('rev-parse', '--abbrev-ref', 'HEAD') : env.GITHUB_REF_NAME;
  if (base === branch) end(`This runs on ${branch}, the branch for the new fixes. Start it on another one.`);
  const run = env.GITHUB_RUN_ID ? `${env.GITHUB_SERVER_URL}/${env.GITHUB_REPOSITORY}/actions/runs/${env.GITHUB_RUN_ID}` : '';
  const last = text.slice(text.lastIndexOf('### Unsnag'));
  const body = join(folder, 'body.md');
  writeFileSync(body, `${after.ok} of ${after.tries} tries work with these fixes, ${before.ok} without any.${still.length ? ` **Still not working: ${still.map((s) => s.replace(/[\\`*_[\]<>|~@#]/g, ' ')).join(', ')}**` : ''}\n\n${last}\n\nPeople see no difference: a fix only sets hidden names, roles and states.${run ? ` The report shows every step, it is at the bottom of [this run](${run}).` : ''}\n`);

  const names = [files.patch, files.script];
  try {
    git('switch', '--quiet', '-C', branch);
    git('add', '--', ...names);
    git('-c', 'user.name=github-actions[bot]', '-c', 'user.email=41898282+github-actions[bot]@users.noreply.github.com', 'commit', '--quiet', '-m', TITLE, '--', ...names);
    git('push', '--quiet', '--force', 'origin', `HEAD:refs/heads/${branch}`);
  } catch { end(`The fixes could not be pushed to ${branch}. The job needs "permissions: contents: write".`); }
  try {
    const [open] = JSON.parse(gh('pr', 'list', '--head', branch, '--state', 'open', '--json', 'url'));
    if (open) { gh('pr', 'edit', open.url, '--body-file', body); console.log(`\n${open.url} is up to date.`); return open.url; }
    const url = gh('pr', 'create', '--head', branch, '--base', base, '--title', TITLE, '--body-file', body).split('\n').at(-1);
    console.log(`\n${url}`);
    return url;
  } catch { return end(`The fixes are on the branch ${branch}, but the pull request could not be opened. The job needs "permissions: pull-requests: write", and under Settings, Actions, General, GitHub Actions must be allowed to create pull requests.`); }
}
