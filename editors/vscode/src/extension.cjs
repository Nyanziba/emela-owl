'use strict';

const vscode = require('vscode');
const { LanguageClient, State } = require('vscode-languageclient/node');
const { isSource, machine, serverOptions } = require('./options.cjs');

let client;
let queue = Promise.resolve();
let disposed = false;
let watchers = [];

async function stop() {
  const previous = client;
  client = undefined;
  for (const watcher of watchers.splice(0)) watcher.dispose();
  if (previous) await previous.dispose();
}

function activate(context) {
  const output = vscode.window.createOutputChannel('Emela Owl');
  const status = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Right, 55);
  status.command = 'emelaLint.showOutput';
  status.name = 'Emela Owl';
  const active = () => vscode.workspace.isTrusted
    && vscode.workspace.getConfiguration('emelaLint').get('enabled', true);
  function display() {
    if (active() && isSource(vscode.window.activeTextEditor?.document)) status.show();
    else status.hide();
  }
  function serverState(instance) {
    if (instance !== client || disposed) return;
    if (instance.state === State.Running) {
      const version = instance.initializeResult?.serverInfo?.version ?? '';
      const frontend = /Emela ([^ ]+)/.exec(version)?.[1] ?? '';
      status.text = ('$(checklist) Emela Owl ' + frontend).trim();
      const mode = instance.initializeResult?.capabilities?.experimental?.emelaOfficial ?? 'off';
      const detail = 'Official warnings: ' + mode + '. Git comparison and suppression audit are CLI checks.';
      status.tooltip = 'Emela Owl ' + version + '\n' + detail + '\nShow Output';
      const serverName = instance.initializeResult?.serverInfo?.name ?? 'emela-owl';
      output.appendLine('Running ' + serverName + ' ' + version + '\n' + detail);
    } else {
      status.text = instance.state === State.Starting
        ? '$(loading~spin) Emela Owl' : '$(warning) Emela Owl stopped';
    }
    display();
  }
  async function start() {
    if (disposed || client || !active()) return;
    const config = vscode.workspace.getConfiguration('emelaLint');
    const server = serverOptions(config, context.extensionPath);
    const compiler = config.get('compilerDiagnostics', 'auto');
    const alsoOfficial = Boolean(vscode.extensions.getExtension('Emela.emela'));
    watchers.push(vscode.workspace.createFileSystemWatcher('**/*.{emel,emelx}'));
    watchers.push(vscode.workspace.createFileSystemWatcher('**/{Pome.toml,Pome.lock}'));
    const policy = machine(config, 'configPath');
    if (policy) {
      const path = require('node:path');
      const pattern = new vscode.RelativePattern(path.dirname(policy), path.basename(policy));
      watchers.push(vscode.workspace.createFileSystemWatcher(pattern));
    }
    const instance = new LanguageClient('emelaLint', 'Emela Owl', server, {
      documentSelector: ['**/*.emel', '**/*.emelx', '**/Pome.toml', '**/Pome.lock']
        .map(pattern => ({ scheme: 'file', pattern })),
      synchronize: { fileEvents: watchers.slice() },
      initializationOptions: {
        compilerDiagnostics: compiler === 'show' || (compiler === 'auto' && !alsoOfficial)
      },
      outputChannel: output,
      diagnosticCollectionName: 'emela-owl',
      // Never silently retry a missing or incompatible user-supplied server.
      initializationFailedHandler: () => false
    });
    client = instance;
    instance.onDidChangeState(() => serverState(instance));
    await instance.start();
  }
  function schedule(restart = false) {
    queue = queue.then(async () => {
      if (restart || !active()) await stop();
      if (!disposed && active() && vscode.workspace.textDocuments.some(isSource)) await start();
      display();
    }).catch(async error => {
      await stop().catch(() => {});
      if (disposed) return;
      const message = String(error.message ?? error);
      output.appendLine(message);
      status.text = '$(warning) Emela Owl unavailable';
      status.tooltip = message;
      display();
      void vscode.window.showErrorMessage('Emela Owl — ' + message, 'Open Settings')
        .then(answer => {
          if (answer) return vscode.commands.executeCommand('workbench.action.openSettings', 'emelaLint');
        });
    });
    return queue;
  }
  context.subscriptions.push(
    output, status,
    vscode.commands.registerCommand('emelaLint.restart', async () => {
      await schedule(true);
      return client?.initializeResult?.serverInfo?.version;
    }),
    vscode.commands.registerCommand('emelaLint.showOutput', () => output.show(true)),
    vscode.window.onDidChangeActiveTextEditor(display),
    vscode.workspace.onDidOpenTextDocument(doc => { if (isSource(doc)) void schedule(); }),
    vscode.workspace.onDidGrantWorkspaceTrust(() => { void schedule(); }),
    vscode.workspace.onDidChangeConfiguration(event => {
      if (event.affectsConfiguration('emelaLint')) void schedule(true);
    })
  );
  return schedule();
}

async function deactivate() {
  disposed = true;
  await queue;
  await stop();
}

module.exports = { activate, deactivate };
