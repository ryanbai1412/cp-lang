// Runs in an extension host started the way a desktop launcher starts VS
// Code: no `cpl` on PATH, only the installer's `~/.cpl/bin/cpl` that
// `cpl setup` records in `cp.server.path`.

import * as assert from 'node:assert/strict';
import * as vscode from 'vscode';
import { serverBinary } from '../../src/client';

export async function run(): Promise<void> {
    assert.equal(serverBinary(), process.env.CPL_INSTALLED);
    const uri = vscode.Uri.joinPath(vscode.workspace.workspaceFolders![0].uri, 'broken.cp');
    const document = await vscode.workspace.openTextDocument(uri);
    await vscode.window.showTextDocument(document);
    const deadline = Date.now() + 60000;
    while (vscode.languages.getDiagnostics(document.uri).length === 0) {
        if (Date.now() > deadline) {
            throw new Error(`no diagnostics from ${process.env.CPL_INSTALLED} with PATH=${process.env.PATH}`);
        }
        await new Promise(resolve => setTimeout(resolve, 100));
    }
    console.log(`ok - ran the recorded cpl without PATH: ${serverBinary()}`);

    // Paths include spaces and shell metacharacters. A successful run requires
    // both the edit and the selected input to reach the installed compiler.
    const folder = vscode.workspace.workspaceFolders![0].uri;
    const source = vscode.Uri.joinPath(folder, 'day 1 & 2.cp');
    const sample = vscode.Uri.joinPath(folder, 'case (1).in');
    await vscode.workspace.fs.writeFile(source, Buffer.from('broken('));
    await vscode.workspace.fs.writeFile(sample, Buffer.from('7\n'));
    const editor = await vscode.window.showTextDocument(source);
    assert.ok(await editor.edit(edit => edit.replace(editor.document.lineAt(0).range, 'let x: Int = read()\nassert(x == 7)\n')));
    const ended: vscode.TaskProcessEndEvent[] = [];
    const listener = vscode.tasks.onDidEndTaskProcess(event => ended.push(event));
    try {
        const run = await vscode.commands.executeCommand<vscode.TaskExecution>('cp.runFile', source, sample);
        assert.ok(run);
        assert.equal(editor.document.isDirty, false);
        const timeout = Date.now() + 30000;
        while (!ended.some(event => event.execution === run)) {
            if (Date.now() > timeout) throw new Error('Run File did not finish');
            await new Promise(resolve => setTimeout(resolve, 100));
        }
        assert.equal(ended.find(event => event.execution === run)?.exitCode, 0);
        console.log('ok - Run File saved the edit and ran the installed compiler on the selected sample');
    } finally {
        listener.dispose();
    }
}
