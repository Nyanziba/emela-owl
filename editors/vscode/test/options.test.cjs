'use strict';
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { isSource, serverOptions } = require('../src/options.cjs');
const manifest = require('../package.json');

function settings(user = {}, workspace = {}) {
  return {
    inspect: key => ({ globalValue: user[key], workspaceValue: workspace[key] }),
    get: (key, fallback) => workspace[key] ?? user[key] ?? fallback
  };
}
function root(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'Emela Owl '));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  fs.mkdirSync(path.join(dir, 'bin'));
  return dir;
}
function executable(dir, name) {
  const file = path.join(dir, name + (process.platform === 'win32' ? '.exe' : ''));
  fs.writeFileSync(file, '', { mode: 0o755 });
  return file;
}

test('no execution in restricted or virtual workspaces and machine-only executable settings', () => {
  assert.equal(manifest.capabilities.untrustedWorkspaces.supported, false);
  assert.equal(manifest.capabilities.virtualWorkspaces.supported, false);
  for (const key of ['serverPath', 'frontend', 'configPath']) {
    assert.equal(manifest.contributes.configuration.properties['emelaLint.' + key].scope, 'machine');
  }
});

test('default to the official Emela 0.30 release and keep 0.29 selectable', () => {
  const frontend = manifest.contributes.configuration.properties['emelaLint.frontend'];
  assert.equal(frontend.default, '0.30.0');
  assert.deepEqual(frontend.enum, ['0.30.0', '0.29.3']);
});

test('workspace settings cannot choose executables or a policy file', t => {
  const dir = root(t);
  const bundled = executable(path.join(dir, 'bin'), 'emela-owl');
  const settingsFromRepository = { serverPath: process.execPath, configPath: 'policy.toml', frontend: '0.29.3' };
  const opts = serverOptions(settings({}, settingsFromRepository), dir, {});
  assert.equal(opts.command, bundled);
  assert.deepEqual(opts.args, ['--lsp', '--review']);
  assert.deepEqual(serverOptions(settings({ official: true }), dir, {}).args, ['--lsp', '--review', '--official']);
  assert.equal(opts.options.shell, false);
  const older = executable(path.join(dir, 'bin'), 'emela-owl-0.29');
  assert.equal(serverOptions(settings({ frontend: '0.29.3' }), dir, {}).command, older);
});

test('empty and relative PATH entries are ignored, explicit arguments preserve spaces', t => {
  const dir = root(t);
  const relative = ['', '.', 'bin'].join(path.delimiter);
  assert.throws(() => serverOptions(settings(), dir, { PATH: relative }));
  const onPath = executable(dir, 'emela-owl');
  assert.equal(serverOptions(settings(), dir, { PATH: dir }).command, onPath);
  const policy = path.join(dir, 'check this.toml');
  const opts = serverOptions(settings({ serverPath: process.execPath, configPath: policy, review: false }), dir);
  assert.equal(opts.command, process.execPath);
  assert.deepEqual(opts.args, ['--lsp', '--config', policy]);
  assert.throws(() => serverOptions(settings({ serverPath: './emela-owl' }), dir));
  assert.throws(() => serverOptions(settings({ serverPath: process.execPath, configPath: 'relative' }), dir));
});

test('only local Emela sources trigger server startup', () => {
  const doc = (fsPath, scheme = 'file') => ({ uri: { scheme, fsPath } });
  for (const name of ['a.emel', 'a.emelx']) assert.equal(isSource(doc(name)), true);
  for (const name of ['x.txt', 'Fake.emel.old', 'Pome.toml']) assert.equal(isSource(doc(name)), false);
  assert.equal(isSource(doc('a.emel', 'https')), false);
});

test('upgrades reuse the VS Code extension id, commands and user preferences', () => {
  assert.equal(manifest.publisher + '.' + manifest.name, 'emela-lint.emela-lint');
  assert.equal(manifest.displayName, 'Emela Owl');
  assert.equal(manifest.contributes.configuration.title, 'Emela Owl');
  assert.ok(manifest.contributes.commands.every(c => c.title.startsWith('Emela Owl: ')));
  assert.deepEqual(manifest.contributes.commands.map(c => c.command), ['emelaLint.restart', 'emelaLint.showOutput']);
  assert.ok(manifest.homepage.includes('/Nyanziba/emela-owl/'));
});

test('prefer Owl, preserve explicit paths, and use the legacy name only for the same frontend', t => {
  const dir = root(t);
  const first = root(t);
  const last = root(t);
  const env = { PATH: [first, last].join(path.delimiter) };
  const legacy = executable(first, 'emela-lint');
  const stable = settings({ frontend: '0.29.3' });
  assert.throws(() => serverOptions(stable, dir, env));
  const legacyStable = executable(first, 'emela-lint-0.29');
  assert.equal(serverOptions(stable, dir, env).command, legacyStable);
  assert.equal(serverOptions(settings(), dir, env).command, legacy);
  const owl = executable(last, 'emela-owl');
  const owlStable = executable(last, 'emela-owl-0.29');
  assert.equal(serverOptions(settings(), dir, env).command, owl);
  assert.equal(serverOptions(stable, dir, env).command, owlStable);
  const bundled = executable(path.join(dir, 'bin'), 'emela-owl');
  assert.equal(serverOptions(settings(), dir, env).command, bundled);
  assert.equal(serverOptions(settings({ serverPath: legacy }), dir, env).command, legacy);
  assert.throws(() => serverOptions(settings({ serverPath: path.join(dir, 'missing') }), dir, env));
});
