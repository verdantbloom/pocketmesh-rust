// Writes the notices for everything the built app contains: THIRD-PARTY.md, a list, and licences.html,
// the full texts, which ships with the app. Fails when a package offers no permissive licence.
//
//   node tools/licences.mjs           writes the files
//   node tools/licences.mjs --check   fails when they are out of date

import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('..', import.meta.url));
const TARGET = 'wasm32-unknown-unknown';
const cargo = (...args) =>
  execFileSync('cargo', args, { cwd: ROOT, encoding: 'utf8', maxBuffer: 1 << 28, stdio: ['ignore', 'pipe', 'inherit'] });

/** Permissive licences, best first, and how a package names the file with the text. */
const PERMISSIVE = [
  ['Apache-2.0', /apache|^licen[cs]e/i],
  ['MIT', /mit|^licen[cs]e(\.md|\.txt)?$/i],
  ['BSD-3-Clause', /bsd|^licen[cs]e(\.md|\.txt)?$/i],
  ['BSD-2-Clause', /bsd|^licen[cs]e(\.md|\.txt)?$/i],
  ['Zlib', /zlib|^licen[cs]e(\.md|\.txt)?$/i],
  ['BSL-1.0', /boost|bsl|^licen[cs]e(\.md|\.txt)?$/i],
  ['Unicode-3.0', /unicode|^licen[cs]e(\.md|\.txt)?$/i],
  ['0BSD', /0bsd|^licen[cs]e(\.md|\.txt)?$/i],
];

/** The licences to follow: one from every part joined with AND. */
function choose(name, expression) {
  // The font package names the licences of all its fonts. The app contains only Hack, see below.
  const text = name === 'epaint_default_fonts' ? 'MIT OR Apache-2.0' : expression.replaceAll('/', ' OR ');
  return text.split(' AND ').map((part) => {
    const offered = part.replace(/[()]/g, '').split(' OR ').map((s) => s.trim());
    const chosen = PERMISSIVE.find(([id]) => offered.includes(id));
    if (!chosen) throw new Error(`${name}: no permissive licence in "${expression}"`);
    return chosen;
  });
}

const metadata = JSON.parse(cargo('metadata', '--format-version=1', '--locked', `--filter-platform=${TARGET}`));
const tree = cargo(
  ...['tree', '--locked', '--package=pmesh-app', `--target=${TARGET}`, '--edges=normal,no-proc-macro'],
  ...['--prefix=none', '--format={p}'],
);
const shipped = new Set(tree.split('\n').map((line) => line.split(' ').slice(0, 2).join(' ')));
const packages = metadata.packages
  .filter((p) => p.source && shipped.has(`${p.name} v${p.version}`))
  .sort((a, b) => `${a.name} ${a.version}`.localeCompare(`${b.name} ${b.version}`, 'en'));

const rows = [];
/** Licence text to the packages it belongs to. */
const texts = new Map();
const add = (text, name) => {
  const clean = text.replaceAll('\r', '').replace(/[ \t]+$/gm, '').trim();
  texts.set(clean, [...(texts.get(clean) ?? []), name]);
};
let apache;
const useApache = [];

for (const p of packages) {
  const folder = dirname(p.manifest_path);
  const files = readdirSync(folder);
  const name = `${p.name} ${p.version}`;
  const chosen = choose(p.name, p.license ?? '');
  for (const [id, pattern] of chosen) {
    if (id === 'Apache-2.0') {
      useApache.push(name);
      if (p.name === 'web-sys') apache = readFileSync(join(folder, 'LICENSE-APACHE'), 'utf8');
      continue;
    }
    const file = files.find((f) => pattern.test(f));
    if (!file) throw new Error(`${name}: no text for ${id} among ${files}`);
    add(readFileSync(join(folder, file), 'utf8'), name);
  }
  for (const file of files.filter((f) => /^notice/i.test(f))) add(readFileSync(join(folder, file), 'utf8'), name);
  if (p.name === 'epaint_default_fonts') {
    add(readFileSync(join(folder, 'fonts/Hack-Regular.txt'), 'utf8'), 'Hack, the font');
  }
  rows.push(`| [${p.name}](https://crates.io/crates/${p.name}) | ${p.version} | ${p.license} | ${chosen.map(([id]) => id).join(', ')} |`);
}
// Not from cargo: the feedback form, copied into feedback/.
add(readFileSync(join(ROOT, 'feedback/LICENSE.txt'), 'utf8'), 'feedback-intake, the feedback form');
add(readFileSync(join(ROOT, 'feedback/vendor/html2canvas.LICENSE.txt'), 'utf8'), 'html2canvas 1.4.1');
if (!apache?.includes('Version 2.0, January 2004')) throw new Error('no Apache-2.0 text');
useApache.push('the Rust standard library');
add(
  `Parts of the Rust standard library's mathematics come from musl:

Copyright © 2005-2020 Rich Felker, et al.

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the "Software"), to deal in the Software without restriction, including without limitation
the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and
to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of
the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO
THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF
CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
DEALINGS IN THE SOFTWARE.`,
  'the Rust standard library',
);

const escape = (s) => s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');
const section = (names, text) => `<h2>${escape(names.join(', '))}</h2>\n<pre>${escape(text)}</pre>\n`;
const html = `<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>pocketmesh: licences</title>
<style>
body { max-width: 60rem; margin: 2rem auto; padding: 0 1rem; font: 15px/1.5 system-ui, sans-serif; }
h2 { font-size: 1rem; margin-top: 2.5rem; }
pre { white-space: pre-wrap; font-size: 0.8rem; }
</style>
<h1>Licences</h1>
<p>pocketmesh's own code is under 0BSD, which asks for nothing. The app also contains the packages below. Where a
package offers a choice, the licence shown here is the one used.</p>
${section(useApache, apache.trim())}${[...texts].map(([text, names]) => section(names, text)).join('')}</html>
`;
const markdown = `# Third-party notices

Written by \`node tools/licences.mjs\`; do not edit.

pocketmesh-rust's own code is under 0BSD (see LICENSE). The built app also contains the packages below, which keep
their own licences, the Rust standard library (MIT OR Apache-2.0) and the font Hack (MIT and Bitstream Vera). The
full texts are in [licences.html](licences.html), which is part of every build and linked from the app's Help.

The package epaint_default_fonts holds more fonts, under OFL-1.1 and the Ubuntu font licence. The app uses only
Hack, and the others are not in the build.

| Package | Version | Offered under | Used under |
|---|---|---|---|
${rows.join('\n')}

Not from crates.io, in \`feedback/\`: the feedback form of feedback-intake (MIT), and html2canvas 1.4.1 (MIT), which
makes the picture for a feedback report.

Build and test tools are not shipped and not listed.
`;

const check = process.argv.includes('--check');
for (const [file, content] of [
  ['THIRD-PARTY.md', markdown],
  ['licences.html', html],
]) {
  const path = join(ROOT, file);
  if (!check) writeFileSync(path, content);
  else if (readFileSync(path, 'utf8') !== content) {
    throw new Error(`${file} is out of date: run node tools/licences.mjs`);
  }
}
console.log(`${packages.length} packages, all under permissive licences`);
