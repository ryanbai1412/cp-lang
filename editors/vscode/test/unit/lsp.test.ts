// Talks to the real `cpl lsp` over stdio with the messages the VS Code
// client sends, so a change on either side of the wire shows up here.
// Use the same compiler as the language tables built by npm test.

import * as assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import * as fs from 'node:fs';
import * as path from 'node:path';
import { test } from 'node:test';
import * as rpc from 'vscode-jsonrpc/node';
import { EXTENSION_ROOT } from './grammar';

const { compiler } = require(path.join(EXTENSION_ROOT, 'scripts', 'language-data.js'));
const URI = 'file:///work/d.cp';
const manifest = JSON.parse(fs.readFileSync(path.join(EXTENSION_ROOT, 'package.json'), 'utf8'));

test('the palette keeps local Run available and gates optional commands on their provider', () => {
    const palette: { command: string; when: string }[] = manifest.contributes.menus.commandPalette;
    const when = (command: string) => palette.find(entry => entry.command === command)?.when ?? '';
    assert.match(when('cp.runFile'), /isWorkspaceTrusted/);
    assert.doesNotMatch(when('cp.runFile'), /cp\.supports/);
    const providers = {
        exec: ['runSample', 'runAllSamples', 'addTest', 'stress', 'trace', 'submit', 'debug', 'toggleLiveValues'],
        import: ['importProblem'],
        clear: ['clearOverlays'],
        show: ['replayCall'],
    };
    for (const [provider, commands] of Object.entries(providers)) {
        for (const command of commands) {
            assert.ok(when(`cp.${command}`).includes(`cp.supports.cpl.${provider}`), command);
        }
    }
    assert.match(manifest.contributes.debuggers[0].when, /cp\.supports\.cpl\.exec/);
});

// One unclosed `(` on line 4 (0-based 3), with a fix; `dist` on line 3 is hoverable.
const SOURCE = ['let n: 1..=10 = read()', 'domain V = 1..=n', 'let dist: [V]Int = 0', 'let s = sum(dist[v] for v in V', 'print(s)', ''].join('\n');

interface Diagnostic {
    range: { start: { line: number; character: number }; end: { line: number; character: number } };
    severity: number;
    code: string;
    source: string;
    message: string;
}

test('cpl lsp serves diagnostics, hover, quick fixes, completion, references, rename and inlay hints', async () => {
    const child = spawn(await compiler(), ['lsp'], { stdio: 'pipe' });
    const connection = rpc.createMessageConnection(
        new rpc.StreamMessageReader(child.stdout),
        new rpc.StreamMessageWriter(child.stdin),
    );
    const published: { uri: string; diagnostics: Diagnostic[] }[] = [];
    let wake: (() => void) | undefined;
    connection.onNotification('textDocument/publishDiagnostics', (params: { uri: string; diagnostics: Diagnostic[] }) => {
        published.push(params);
        wake?.();
    });
    const nextDiagnostics = async (): Promise<Diagnostic[]> => {
        if (published.length === 0) {
            await new Promise<void>(resolve => (wake = resolve));
        }
        const result = published.shift()!;
        assert.equal(result.uri, URI);
        return result.diagnostics;
    };
    connection.listen();
    try {
        const init = await connection.sendRequest<{
            capabilities: Record<string, unknown>;
            serverInfo: { name: string; version: string };
        }>('initialize', { processId: process.pid, rootUri: null, capabilities: {} });
        assert.equal(init.serverInfo.name, 'cpl');
        assert.match(init.serverInfo.version, /^\d+\.\d+\.\d+/);
        assert.equal(init.capabilities.hoverProvider, true);
        assert.equal(init.capabilities.definitionProvider, true);
        assert.equal(init.capabilities.referencesProvider, true);
        assert.deepEqual(init.capabilities.renameProvider, { prepareProvider: true });
        assert.equal(init.capabilities.documentSymbolProvider, true);
        assert.equal(init.capabilities.inlayHintProvider, true);
        assert.deepEqual(init.capabilities.completionProvider, { resolveProvider: false, triggerCharacters: ['.'] });
        assert.deepEqual(init.capabilities.signatureHelpProvider, {
            triggerCharacters: ['(', ','],
            retriggerCharacters: [')'],
        });
        assert.deepEqual(init.capabilities.codeActionProvider, { codeActionKinds: ['quickfix'] });
        assert.deepEqual(init.capabilities.textDocumentSync, { openClose: true, change: 2 });
        await connection.sendNotification('initialized', {});

        await connection.sendNotification('textDocument/didOpen', {
            textDocument: { uri: URI, languageId: 'cp', version: 1, text: SOURCE },
        });
        const diagnostics = await nextDiagnostics();
        assert.equal(diagnostics.length, 1);
        const [unclosed] = diagnostics;
        assert.equal(unclosed.code, 'E0101');
        assert.equal(unclosed.source, 'cpl');
        assert.equal(unclosed.severity, 1);
        assert.deepEqual(unclosed.range.start, { line: 3, character: 11 });
        assert.match(unclosed.message, /never closed/);

        const hover = await connection.sendRequest<{ contents: { kind: string; value: string } }>('textDocument/hover', {
            textDocument: { uri: URI },
            position: { line: 2, character: 5 },
        });
        assert.equal(hover.contents.kind, 'markdown');
        const fence = /^```(\w+)\nlet dist\n```\n\n`\[V\]Int`/.exec(hover.contents.value);
        assert.ok(fence, hover.contents.value);
        assert.ok(manifest.contributes.languages[0].aliases.includes(fence[1]), 'hover code uses the CP grammar');

        const actions = await connection.sendRequest<
            { title: string; kind: string; edit: { changes: Record<string, { newText: string }[]> } }[]
        >('textDocument/codeAction', {
            textDocument: { uri: URI },
            range: unclosed.range,
            context: { diagnostics },
        });
        assert.deepEqual(actions.map(action => action.kind), ['quickfix']);
        assert.equal(actions[0].title, 'insert `)`');
        assert.deepEqual(actions[0].edit.changes[URI].map(edit => edit.newText), [')']);

        // Applying the fix as an incremental change clears the error.
        const fix = actions[0].edit.changes[URI][0] as { newText: string; range: Diagnostic['range'] };
        await connection.sendNotification('textDocument/didChange', {
            textDocument: { uri: URI, version: 2 },
            contentChanges: [{ range: fix.range, text: fix.newText }],
        });
        assert.deepEqual(await nextDiagnostics(), []);

        const symbols = await connection.sendRequest<{ name: string }[]>('textDocument/documentSymbol', {
            textDocument: { uri: URI },
        });
        // The outline lists declarations. Top-level let statements are in scope for completion.
        assert.deepEqual(symbols.map(symbol => symbol.name), ['V']);

        // Completion inside `print(` offers the file's names with their types.
        const completion = await connection.sendRequest<{ items: { label: string; detail?: string }[] }>(
            'textDocument/completion',
            { textDocument: { uri: URI }, position: { line: 4, character: 6 } },
        );
        const dist = completion.items.find(item => item.label === 'dist');
        assert.ok(dist, 'completion offers `dist`');
        assert.match(dist.detail ?? '', /\[V\]Int/);

        // `dist` is declared on line 3 and read on line 4 (0-based 2 and 3).
        const references = await connection.sendRequest<{ range: Diagnostic['range'] }[]>('textDocument/references', {
            textDocument: { uri: URI },
            position: { line: 2, character: 5 },
            context: { includeDeclaration: true },
        });
        assert.deepEqual(references.map(ref => ref.range.start), [
            { line: 2, character: 4 },
            { line: 3, character: 12 },
        ]);
        const rename = await connection.sendRequest<{ changes: Record<string, { newText: string; range: Diagnostic['range'] }[]> }>(
            'textDocument/rename',
            { textDocument: { uri: URI }, position: { line: 3, character: 13 }, newName: 'best' },
        );
        assert.deepEqual(
            rename.changes[URI].map(edit => [edit.range.start.line, edit.newText]),
            [[2, 'best'], [3, 'best']],
        );

        const hints = await connection.sendRequest<{ label: string; position: Diagnostic['range']['start'] }[]>('textDocument/inlayHint', {
            textDocument: { uri: URI },
            range: { start: { line: 0, character: 0 }, end: { line: 5, character: 0 } },
        });
        // Only s has an inferred type. The explicit annotations on n and dist stay uncluttered.
        assert.deepEqual(hints.map(({ label, position }) => [label, position]), [
            [': Int', { line: 3, character: 5 }],
        ]);

        await connection.sendRequest('shutdown');
        const exited = new Promise<number | null>(resolve => child.on('exit', resolve));
        await connection.sendNotification('exit');
        assert.equal(await exited, 0);
    } finally {
        connection.dispose();
        child.kill();
    }
});
