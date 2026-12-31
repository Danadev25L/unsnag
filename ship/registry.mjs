// A small npm registry and download server for this computer, so that a release can be tried before it is out.
//   node ship/registry.mjs <port>      packages from dist/npm, files from dist/release
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { createServer } from 'node:http';

process.chdir(new URL('..', import.meta.url).pathname);
const packages = {};
for (const file of readdirSync('dist/npm').filter((f) => f.endsWith('.tgz'))) {
  const card = JSON.parse(execFileSync('tar', ['-xzOf', `dist/npm/${file}`, 'package/package.json'], { encoding: 'utf8' }));
  packages[card.name] = { card, file, integrity: `sha512-${createHash('sha512').update(readFileSync(`dist/npm/${file}`)).digest('base64')}` };
}

createServer((ask, answer) => {
  const [, first, file] = decodeURIComponent(new URL(ask.url, 'http://x').pathname).split('/');
  const found = packages[first];
  if (first === 'npm' || first === 'release') {
    const path = `dist/${first}/${file}`;
    if (!file || !existsSync(path)) return answer.writeHead(404).end();
    return answer.writeHead(200, { 'content-type': 'application/octet-stream' }).end(readFileSync(path));
  }
  if (!found) return answer.writeHead(404, { 'content-type': 'application/json' }).end('{"error":"not found"}');
  const { card, integrity } = found;
  const dist = { tarball: `http://${ask.headers.host}/npm/${found.file}`, integrity };
  answer.writeHead(200, { 'content-type': 'application/json' });
  answer.end(JSON.stringify({ name: card.name, 'dist-tags': { latest: card.version }, versions: { [card.version]: { ...card, dist } } }));
}).listen(Number(process.argv[2] ?? 0), function ready() {
  console.log(this.address().port);
});
