'use strict';

const path = require('node:path');
const fs = require('node:fs');

function machine(config, name) {
  const value = config.inspect(name);
  return value?.globalValue ?? value?.defaultValue ?? '';
}

function executable(file) {
  try {
    fs.accessSync(file, fs.constants.X_OK);
    return fs.statSync(file).isFile();
  } catch {
    return false;
  }
}

function serverOptions(config, extensionPath, env = process.env) {
  const explicit = machine(config, 'serverPath');
  const configFile = machine(config, 'configPath');
  const old = machine(config, 'frontend') === '0.29.3';
  const suffix = process.platform === 'win32' ? '.exe' : '';
  const ending = (old ? '-0.29' : '') + suffix;
  const name = 'emela-owl' + ending;
  let command;
  if (explicit) {
    if (!path.isAbsolute(explicit) || !executable(explicit)) {
      throw new Error('Set emelaLint.serverPath to an absolute path to an executable.');
    }
    command = explicit;
  } else {
    // Prefer Owl even when an old CLI occurs earlier in PATH. Never search
    // a relative or empty PATH segment, or switch the requested frontend.
    const dirs = [path.join(extensionPath, 'bin')];
    for (const dir of (env.PATH ?? '').split(path.delimiter)) {
      if (path.isAbsolute(dir)) dirs.push(dir);
    }
    command = [name, 'emela-lint' + ending]
      .flatMap(file => dirs.map(dir => path.join(dir, file))).find(executable);
    if (!command) throw new Error('Cannot find ' + name + '. Set emelaLint.serverPath in User Settings.');
  }
  const args = ['--lsp'];
  if (config.get('review', true)) args.push('--review');
  if (config.get('official', false)) args.push('--official');
  if (configFile) {
    if (!path.isAbsolute(configFile)) throw new Error('emelaLint.configPath must be an absolute path.');
    args.push('--config', configFile);
  }
  return { command, args, options: { cwd: extensionPath, shell: false } };
}

function isSource(doc) {
  return doc?.uri.scheme === 'file' && /\.emelx?$/.test(doc.uri.fsPath);
}

module.exports = { serverOptions, isSource, machine };
