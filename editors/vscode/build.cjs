'use strict';

// Bundle only the runtime client. Attach license texts for the npm packages
// that esbuild actually included instead of shipping the development tree.
const fs = require('node:fs');
const path = require('node:path');
const esbuild = require('esbuild');
const { metafile } = esbuild.buildSync({
  entryPoints: ['src/extension.cjs'],
  outfile: 'out/extension.cjs',
  platform: 'node',
  format: 'cjs',
  bundle: true,
  external: ['vscode'],
  target: 'node18',
  metafile: true,
  minify: true,
  legalComments: 'inline'
});
const roots = new Set();
for (const input of Object.keys(metafile.inputs)) {
  if (!input.startsWith('node_modules/')) continue;
  const parts = input.split('/');
  const first = parts.lastIndexOf('node_modules') + 1;
  roots.add(parts.slice(0, first + (parts[first].startsWith('@') ? 2 : 1)).join('/'));
}
const licenses = [...roots].sort().map(root => {
  const info = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
  const filename = fs.readdirSync(root).find(name => /^licen[sc]e(\.(md|txt))?$/i.test(name));
  if (!filename) throw new Error('Missing license text for ' + info.name);
  return [info.name + ' ' + info.version, fs.readFileSync(path.join(root, filename), 'utf8').trim()].join('\n');
});
fs.writeFileSync('out/THIRD-PARTY-NOTICES.txt', licenses.join('\n\n' + '='.repeat(72) + '\n\n') + '\n');
console.log('Bundled client with ' + licenses.length + ' third-party notices.');
