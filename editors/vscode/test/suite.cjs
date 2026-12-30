'use strict';
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vscode = require('vscode');

async function waitFor(read, label) {
  const until = Date.now() + 18000;
  while (Date.now() < until) {
    const value = await read();
    if (value) return value;
    await new Promise(resolve => setTimeout(resolve, 90));
  }
  throw new Error('Timed out waiting for ' + label);
}

async function run() {
  const root = process.env.EMELA_LINT_HOST_TMP;
  const filename = path.join(root, 'workspace', 'sample.emel');
  const original = fs.readFileSync(filename, 'utf8');
  const doc = await vscode.workspace.openTextDocument(filename);
  const editor = await vscode.window.showTextDocument(doc);
  const extension = vscode.extensions.getExtension('emela-lint.emela-lint');
  assert.ok(extension);
  assert.equal(extension.packageJSON.displayName, 'Emela Owl');
  const source = process.env.EMELA_OWL_EXPECT_SOURCE || 'emela-owl';
  await extension.activate();
  const version = await vscode.commands.executeCommand('emelaLint.restart');
  assert.ok(version?.includes('Emela ' + process.env.EMELA_LINT_FRONTEND + ' '), 'Unexpected server ' + version);
  const diagnostics = () => vscode.languages.getDiagnostics(doc.uri).filter(d => d.source === source);
  const replace = async text => assert.ok(await editor.edit(edit => edit.replace(
    new vscode.Range(doc.positionAt(0), doc.positionAt(doc.getText().length)), text
  )));
  await replace('pub fn price(n: Int) { n * 2 }\nfn missing() { todo() }\n');
  await waitFor(() => diagnostics().find(d => d.code === 'EL001'), 'EL alongside official diagnostics');
  const official = () => vscode.languages.getDiagnostics(doc.uri)
    .find(d => d.source === 'emela' && d.code === 'W3003');
  if (process.env.EMELA_LINT_FRONTEND === '0.30.0-dev') {
    const warning = await waitFor(official, 'official lint');
    assert.equal(warning.severity, vscode.DiagnosticSeverity.Warning);
    assert.equal(doc.getText(warning.range), 'price');
  } else {
    assert.equal(official(), undefined);
  }
  await replace('# 🙂 日本語\nfn ready(b: Bool) { if b { True } else { False } }\n');
  const review = await waitFor(() => diagnostics().find(d => d.code === 'EL619'), 'review diagnostic');
  assert.equal(review.severity, vscode.DiagnosticSeverity.Information);
  assert.equal(doc.getText(review.range), 'if b { True } else { False }');
  // VS Code cancels an in-flight query when another provider registers.
  // Only repeat the lookup on the same document version, never the edit.
  const versionAtReview = doc.version;
  const fixes = await waitFor(async () => {
    assert.equal(doc.version, versionAtReview);
    try {
      return await vscode.commands.executeCommand('vscode.executeCodeActionProvider', doc.uri, review.range, 'quickfix');
    } catch (error) {
      if (error instanceof vscode.CancellationError ||
          (error?.name === 'Canceled' && error?.message === 'Canceled')) return undefined;
      throw error;
    }
  }, 'quick fix query to complete');
  assert.equal(doc.version, versionAtReview);
  const fix = fixes.find(f => f.title.includes('EL619'));
  assert.ok(fix?.edit, 'Missing verified quick fix');
  assert.ok(await vscode.workspace.applyEdit(fix.edit));
  await waitFor(() => diagnostics().length === 0, 'diagnostic removal after quick fix');
  assert.equal(doc.getText(), '# 🙂 日本語\n' + original);
  await replace('fn f() { ("🙂", todo()) }\n');
  const warning = await waitFor(() => diagnostics().find(d => d.code === 'EL001'), 'default diagnostic');
  assert.equal(doc.getText(warning.range), 'todo()');
  assert.equal(warning.severity, vscode.DiagnosticSeverity.Warning);
  assert.equal(fs.readFileSync(filename, 'utf8'), original);
  await vscode.commands.executeCommand('workbench.action.files.revert');
  await waitFor(() => diagnostics().length === 0, 'diagnostic removal on revert');
  fs.writeFileSync(path.join(root, 'passed'), version);
}

module.exports = { run };
