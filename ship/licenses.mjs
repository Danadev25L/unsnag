#!/usr/bin/env node
// Writes THIRD-PARTY.txt: the work of other people that is inside the programs, and the text of every license.
//   node ship/licenses.mjs           writes it
//   node ship/licenses.mjs --check   only says whether it is up to date
// Cargo knows which packages get into a program, and their texts lie in the folders where it keeps the sources.
import { execFileSync } from 'node:child_process';
import { existsSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

process.chdir(new URL('..', import.meta.url).pathname);
const FILE = 'THIRD-PARTY.txt';
const tool = JSON.parse(readFileSync('ship/tool.json', 'utf8'));
const systems = readFileSync('ship/build.sh', 'utf8').match(/^all="(.*)"$/m)[1].split(' ');

/** These fit to a program with the MIT license, as long as their text comes along. A new one has to be read before it is added. */
const FIT = ['MIT', 'MIT-0', 'ISC', 'Apache-2.0', 'BSD-2-Clause', 'BSD-3-Clause', '0BSD', 'Zlib', 'Unicode-3.0', 'CDLA-Permissive-2.0', 'MPL-2.0', 'ZPL-2.1'];

/** What is in the programs besides packages. The rest of the list is in ship/tool.json, because every tool has its own. */
const BESIDES = [
  { name: 'the standard library of Rust', license: 'MIT OR Apache-2.0', from: 'https://github.com/rust-lang/rust', files: ['ship/licenses/rust.txt'] },
  { name: 'musl, in the programs for Linux', license: 'MIT', from: 'https://musl.libc.org', files: ['ship/licenses/musl.txt'] },
  { name: 'mingw-w64, in the program for Windows', license: 'ZPL-2.1', from: 'https://www.mingw-w64.org', files: ['ship/licenses/mingw-w64.txt'] },
  { name: 'zig, small functions for Linux and Windows', license: 'MIT', from: 'https://ziglang.org', files: ['ship/licenses/zig.txt'] },
  ...tool.inside,
];

// ---------------------------------------------------------------- licenses

/** "(MIT OR ISC) AND Zlib" becomes [[MIT, ISC], [Zlib]]: all of them count, but of each one only one that we choose */
function choices(license) {
  if (/\([^()]* AND /.test(license)) throw new Error(`"${license}" is too difficult for this script.`);
  return license.replaceAll('/', ' OR ').split(' AND ').map((part) => part.replace(/[()]/g, '').trim().split(/\s+OR\s+/));
}

/** The licenses that we take: MIT where it is offered, otherwise the first one that fits */
function taken({ name, license }) {
  if (!license) throw new Error(`${name} does not say which license it has.`);
  return choices(license).map((offered) => {
    const one = offered.includes('MIT') ? 'MIT' : offered.find((l) => FIT.includes(l));
    if (!one) throw new Error(`${name} has the license ${license}. Does that fit to MIT? Then it belongs into the list in ship/licenses.mjs.`);
    return one;
  });
}

/** The license files in the folder of a package, without those of the licenses that it offers and we do not take */
function files(p) {
  const word = (license) => license.toLowerCase().split('-')[0];
  const ours = taken(p).map(word);
  const others = choices(p.license).flat().map(word).filter((w) => !ours.includes(w));
  return readdirSync(dirname(p.manifest_path), { recursive: true, withFileTypes: true })
    .filter((f) => f.isFile() && /^(un)?(licen[cs]e|copying|copyright|notice)/i.test(f.name) && !/\.(rs|c|h|py)$/.test(f.name))
    .filter((f) => !f.name.toLowerCase().split(/[^a-z0-9]+/).some((w) => others.includes(w)))
    .map((f) => join(f.parentPath, f.name)).sort();
}

/** The texts in these files. A short one that names nobody only says in which other file the license is. */
const texts = (files) => [...new Set(files
  .map((f) => readFileSync(f, 'utf8').replace(/\r/g, '').replace(/[ \t]+$/gm, '').replace(/^\n+|\n+$/g, ''))
  .filter((text) => text.length > 400 || /copyright/i.test(text)))];

// ---------------------------------------------------------------- what is inside

/** All packages that a program needs on one of the systems, without our own */
function packages() {
  const cargo = (...args) => execFileSync('cargo', args, { encoding: 'utf8', maxBuffer: 1e9 });
  const all = (option) => systems.flatMap((s) => [option, s]);
  // The metadata alone would name some that no program contains, because it does not work out every feature.
  const names = cargo('tree', '--locked', '--edges', 'normal', '--prefix', 'none', ...all('--target'))
    .split('\n').filter(Boolean).map((line) => line.split(' ').slice(0, 2).join(' '));
  const about = JSON.parse(cargo('metadata', '--locked', '--format-version', '1', ...all('--filter-platform'))).packages;
  const inside = [...new Set(names)].map((name) => about.find((p) => `${p.name} v${p.version}` === name));
  const [maker] = inside[0].authors;
  return inside.filter((p) => p.authors[0] !== maker).sort((a, b) => (`${a.name} ${a.version}` < `${b.name} ${b.version}` ? -1 : 1))
    .map((p) => ({ name: `${p.name} ${p.version}`, license: p.license, from: p.repository ?? `https://crates.io/crates/${p.name}`, files: files(p) }));
}

// ---------------------------------------------------------------- the file

const table = (things) => things.map(({ name, license, from }) => {
  const wide = (key) => Math.max(...things.map((t) => t[key].length));
  return `${name.padEnd(wide('name'))}  ${license.padEnd(wide('license'))}  ${from}`;
}).join('\n');

const things = [...BESIDES, ...packages()];
things.forEach(taken);
const groups = new Map();
const silent = [];
for (const thing of things) {
  const all = texts(thing.files);
  if (!all.length) silent.push(thing);
  for (const text of all) groups.set(text, [...(groups.get(text) ?? []), thing]);
}
const line = '='.repeat(100);
const result = `${tool.title} has the MIT license, see LICENSE. The work of other people is inside its programs, too, or helped to build them.
This file names it, with the license that it has, the address where its source is, and the text of the license.
Where a choice is offered and the text of the MIT license is there, that one counts. Equal texts stand here only once.
Written by ship/licenses.mjs.
${silent.length ? `\n${line}\nThese say which license they have, but bring no file with its text:\n\n${table(silent)}\n` : ''}
${[...groups].map(([text, things]) => `${line}\n${table(things)}\n${'-'.repeat(100)}\n\n${text}\n`).join('\n')}`;

if (process.argv[2] !== '--check') {
  writeFileSync(FILE, result);
  console.log(`${FILE}: ${things.length} parts, ${groups.size} texts, ${Math.round(result.length / 1000)} KB, ${silent.length} without a text`);
} else if (!existsSync(FILE) || readFileSync(FILE, 'utf8') !== result) {
  console.error(`${FILE} is not up to date. Please run this and commit it: node ship/licenses.mjs`);
  process.exit(1);
}
