#!/usr/bin/env node
// Makes all that people download, from the programs in dist/bin (ship/build.sh puts them there):
//   dist/npm/       the packages for npm
//   dist/release/   the files of the GitHub release, their sums, and install.sh
//   server.json     for the MCP Registry
//   Formula/        for Homebrew
// The last two belong into the repository.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmodSync, copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { crc32, deflateRawSync, gzipSync } from 'node:zlib';

process.chdir(new URL('..', import.meta.url).pathname);
const tool = JSON.parse(readFileSync('ship/tool.json', 'utf8'));
const cargo = JSON.parse(execFileSync('cargo', ['metadata', '--no-deps', '--format-version', '1'], { encoding: 'utf8' }));
const { name, version, description, license, keywords, authors } = cargo.packages[0];
const [, maker, page] = authors[0].match(/^(.*) \((.*)\)$/);
const site = `https://github.com/${tool.owner}/${name}`;
const download = `${site}/releases/download/v${version}`;

/** Every system: how Rust calls it, how npm calls it, how people call it */
const SYSTEMS = [
  { rust: 'aarch64-apple-darwin', os: 'darwin', cpu: 'arm64', says: 'macOS with an Apple chip' },
  { rust: 'x86_64-apple-darwin', os: 'darwin', cpu: 'x64', says: 'macOS with an Intel chip' },
  { rust: 'aarch64-unknown-linux-musl', os: 'linux', cpu: 'arm64', says: 'Linux on ARM' },
  { rust: 'x86_64-unknown-linux-musl', os: 'linux', cpu: 'x64', says: 'Linux' },
  { rust: 'x86_64-pc-windows-gnu', os: 'win32', cpu: 'x64', says: 'Windows' },
].map((s) => {
  const program = `${name}${s.os === 'win32' ? '.exe' : ''}`;
  return { ...s, program, file: `dist/bin/${s.rust}/${program}`, part: `${name}-${s.os}-${s.cpu}`, folder: `${name}-${version}-${s.rust}` };
});
const ready = SYSTEMS.filter((s) => existsSync(s.file));
const papers = ['README.md', 'LICENSE', 'THIRD-PARTY.txt'].filter((f) => existsSync(f));

const json = (value) => `${JSON.stringify(value, null, 2)}\n`;
const sum = (data) => createHash('sha256').update(data).digest('hex');

// ---------------------------------------------------------------- the MCP Registry

/** Its name there. The package on npm has to say the same one, so the registry knows that both have the same maker. */
const mcpName = `io.github.${tool.owner}/${name}`;

function forRegistry() {
  writeFileSync('server.json', json({
    $schema: 'https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json',
    name: mcpName, title: tool.title, description: tool.desc, version,
    repository: { url: site, source: 'github' },
    packages: [{
      registryType: 'npm', identifier: name, version, transport: { type: 'stdio' },
      // Without this word it is no server.
      packageArguments: [{ type: 'positional', value: 'mcp' }],
    }],
  }));
}

// ---------------------------------------------------------------- npm

/** What is the same in the package.json of every package */
const card = { version, author: { name: maker, url: page }, license, homepage: `${site}#readme`, repository: { type: 'git', url: `git+${site}.git` }, bugs: `${site}/issues` };

/** Writes the folder of a package and packs it. `files`: where each one comes from */
function pack(card, files) {
  const folder = `dist/packages/${card.name}`;
  mkdirSync(`${folder}/bin`, { recursive: true });
  writeFileSync(`${folder}/package.json`, json(card));
  for (const [to, from] of Object.entries(files)) copyFileSync(from, `${folder}/${to}`);
  const program = Object.keys(files)[0];
  chmodSync(`${folder}/${program}`, 0o755);
  if (!files['README.md']) writeFileSync(`${folder}/README.md`, `# ${card.name}\n\n${card.description}\n`);
  return execFileSync('npm', ['pack', '--silent', '--ignore-scripts', '--pack-destination', '../../npm'], { cwd: folder, encoding: 'utf8' }).trim();
}

function forNpm() {
  mkdirSync('dist/npm', { recursive: true });
  const parts = ready.map((s) => pack({
    name: s.part, description: `${tool.title} for ${s.says}. Please install the package ${name}, it brings this one along.`, ...card,
    os: [s.os], cpu: [s.cpu],
    // Yarn keeps packages in zip files if it may, and from there no program can be started.
    preferUnplugged: true,
  }, { [s.program]: s.file, LICENSE: 'LICENSE', 'THIRD-PARTY.txt': 'THIRD-PARTY.txt' }));
  const main = pack({
    name, mcpName, description, ...card,
    // Cargo allows five, npm more.
    keywords: [...new Set([...keywords, ...tool.keywords])],
    type: 'commonjs',
    bin: { [name]: `bin/${name}.js` },
    engines: { node: '>=18' },
    optionalDependencies: Object.fromEntries(SYSTEMS.map((s) => [s.part, version])),
  }, { [`bin/${name}.js`]: 'ship/start.js', ...Object.fromEntries([...papers, ...tool.files].map((f) => [f, f])) });
  // The main one comes last: whoever installs it at that moment finds its parts.
  return [...parts, main];
}

// ---------------------------------------------------------------- the files of a release

/** A tar file. Written here, because the tar of every system puts something else about this computer into it. */
function tar(files) {
  const parts = files.flatMap(({ name, data, mode }) => {
    const head = Buffer.alloc(512);
    const put = (text, at) => head.write(text, at, 'latin1');
    const octal = (n, size) => `${n.toString(8).padStart(size - 1, '0')}\0`;
    put(name, 0);
    put(octal(mode, 8) + octal(0, 8) + octal(0, 8) + octal(data.length, 12) + octal(day, 12) + ' '.repeat(8) + '0', 100);
    put('ustar\x0000root', 257);
    put('root', 297);
    put(`${head.reduce((a, b) => a + b).toString(8).padStart(6, '0')}\0 `, 148);
    return [head, data, Buffer.alloc((512 - (data.length % 512)) % 512)];
  });
  return gzipSync(Buffer.concat([...parts, Buffer.alloc(1024)]), { level: 9 });
}

/** A zip file, for Windows */
function zip(files) {
  const when = new Date(day * 1000);
  const date = ((when.getUTCFullYear() - 1980) << 9) | ((when.getUTCMonth() + 1) << 5) | when.getUTCDate();
  const [parts, list] = [[], []];
  let at = 0;
  for (const { name, data } of files) {
    const small = deflateRawSync(data, { level: 9 });
    const about = Buffer.alloc(26);
    [20, 0, 8, 0, date].forEach((n, i) => about.writeUInt16LE(n, i * 2));
    [crc32(data), small.length, data.length].forEach((n, i) => about.writeUInt32LE(n, 10 + i * 4));
    about.writeUInt16LE(name.length, 22);
    const place = Buffer.alloc(14);
    place.writeUInt32LE(at, 10);
    parts.push(Buffer.from('PK\x03\x04'), about, Buffer.from(name), small);
    list.push(Buffer.from('PK\x01\x02\x14\x00'), about, place, Buffer.from(name));
    at += 30 + name.length + small.length;
  }
  const end = Buffer.alloc(18);
  [0, 0, files.length, files.length].forEach((n, i) => end.writeUInt16LE(n, i * 2));
  [list.reduce((n, b) => n + b.length, 0), at].forEach((n, i) => end.writeUInt32LE(n, 8 + i * 4));
  return Buffer.concat([...parts, ...list, Buffer.from('PK\x05\x06'), end]);
}

function forGitHub() {
  mkdirSync('dist/release', { recursive: true });
  const sums = {};
  for (const s of ready) {
    const files = [s.file, ...papers].map((from, i) => ({
      name: `${s.folder}/${from.split('/').pop()}`, data: readFileSync(from), mode: i ? 0o644 : 0o755,
    }));
    const [data, end] = s.os === 'win32' ? [zip(files), 'zip'] : [tar(files), 'tar.gz'];
    sums[`${s.folder}.${end}`] = sum(data);
    writeFileSync(`dist/release/${s.folder}.${end}`, data);
  }
  const lines = Object.entries(sums).map(([file, sum]) => `${sum}  ${file}`);
  const script = readFileSync('ship/install.sh', 'utf8').replace(/@(\w+)@/g, (_, word) => (
    { NAME: name, TITLE: tool.title, VERSION: version, SITE: site, SUMS: lines.join('\n') }[word]));
  writeFileSync('dist/release/install.sh', script);
  writeFileSync('dist/release/SHA256SUMS', `${[...lines, `${sum(script)}  install.sh`].join('\n')}\n`);
  return sums;
}

// ---------------------------------------------------------------- Homebrew

function forHomebrew(sums) {
  const one = (os, cpu) => {
    const s = SYSTEMS.find((s) => s.os === os && s.cpu === cpu);
    return `    on_${cpu === 'arm64' ? 'arm' : 'intel'} do
      url "${download}/${s.folder}.tar.gz"
      sha256 "${sums[`${s.folder}.tar.gz`]}"
    end`;
  };
  mkdirSync('Formula', { recursive: true });
  writeFileSync(`Formula/${name}.rb`, `# Written by ship/pack.mjs. To install: brew tap ${tool.owner}/${name} ${site} && brew install ${tool.owner}/${name}/${name}
# (the short name alone is not enough, because Homebrew wants to know that you trust this place)
class ${tool.title} < Formula
  desc "${tool.desc}"
  homepage "${site}"
  version "${version}"
  license "${license}"

  on_macos do
${one('darwin', 'arm64')}
${one('darwin', 'x64')}
  end
  on_linux do
${one('linux', 'arm64')}
${one('linux', 'x64')}
  end

  def install
    bin.install "${name}"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/${name} --version")
  end
end
`);
}

// ---------------------------------------------------------------- all of it

/** The day of the last change, so that the same source gives the same files */
const day = Number(execFileSync('git', ['log', '-1', '--format=%ct'], { encoding: 'utf8' }));
for (const old of ['dist/npm', 'dist/packages', 'dist/release']) rmSync(old, { recursive: true, force: true });
forRegistry();
const packages = forNpm();
const sums = forGitHub();
const missing = SYSTEMS.filter((s) => !ready.includes(s));
if (missing.length) console.log(`This is not a complete release, and there is no formula. Not built: ${missing.map((s) => s.rust).join(', ')}`);
else forHomebrew(sums);
writeFileSync('dist/npm/order.txt', packages.map((p) => `${p}\n`).join(''));
console.log(`${name} ${version}: ${packages.length} packages in dist/npm, ${Object.keys(sums).length + 2} files in dist/release`);
