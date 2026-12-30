'use strict';
// Use a dedicated extension host with temporary user, extension and project
// directories. No extension is installed into the developer's editor.
const { spawn } = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');

const exe = process.env.VSCODE_EXECUTABLE;
if (!exe || !path.isAbsolute(exe)) throw new Error('Set VSCODE_EXECUTABLE to the editor executable.');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'emela-owl-host-'));
const extension = process.env.EMELA_LINT_EXTENSION || path.resolve(__dirname, '..');
const data = path.join(tmp, 'data');
const workspace = path.join(tmp, 'workspace');
const version = process.env.EMELA_LINT_FRONTEND || '0.30.0-dev';
const settings = {
  'telemetry.telemetryLevel': 'off',
  'update.mode': 'none',
  'extensions.autoUpdate': false,
  'extensions.autoCheckUpdates': false,
  'workbench.startupEditor': 'none',
  'files.autoSave': 'off',
  'emelaLint.frontend': version,
  'emelaLint.official': true,
  'emelaLint.compilerDiagnostics': 'hide',
  'emelaLint.serverPath': process.env.EMELA_LINT_BIN || ''
};
fs.mkdirSync(path.join(data, 'User'), { recursive: true });
fs.writeFileSync(path.join(data, 'User', 'settings.json'), JSON.stringify(settings));
fs.mkdirSync(workspace);
fs.writeFileSync(path.join(workspace, 'sample.emel'), 'fn ready(b: Bool) { b }\n');
const env = { ...process.env, EMELA_LINT_FRONTEND: version, EMELA_LINT_HOST_TMP: tmp };
for (const key of Object.keys(env)) {
  if (key === 'ELECTRON_RUN_AS_NODE' || key.startsWith('VSCODE_')) delete env[key];
}
const processUnderTest = spawn(exe, [
  '--user-data-dir=' + data, '--extensions-dir=' + path.join(tmp, 'extensions'),
  '--disable-extensions', '--disable-workspace-trust', '--disable-updates',
  '--disable-telemetry', '--skip-welcome', '--skip-release-notes',
  '--extensionDevelopmentPath=' + extension,
  '--extensionTestsPath=' + path.join(__dirname, 'suite.cjs'),
  workspace
], { env, stdio: 'inherit' });
const timer = setTimeout(() => {
  console.error('VS Code extension test timed out.');
  processUnderTest.kill();
}, 90000);
processUnderTest.once('close', code => {
  clearTimeout(timer);
  const success = fs.existsSync(path.join(tmp, 'passed'));
  if (success && code === 0) {
    // On Windows, helpers may still hold profile files after Code exits.
    fs.rm(tmp, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 }, error => {
      if (error) {
        console.error('VS Code profile cleanup failed.', error);
        process.exitCode = 1;
        return;
      }
      console.log('VS Code host OK — Emela ' + version);
    });
  } else {
    console.error('VS Code host failed. Test logs at ' + tmp);
    process.exitCode = 1;
  }
});
