// Runs in the extension host. Each test drives the extension through the
// same commands the editor uses, against the real `cpl lsp`.

import * as assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import * as vscode from 'vscode';
import type { CpApi } from '../../src/extension';

const extension = () => vscode.extensions.getExtension<CpApi>('cp-lang.cp-lang')!;
const folder = () => vscode.workspace.workspaceFolders![0].uri;
const file = (name: string) => vscode.Uri.joinPath(folder(), name);

async function until<T>(what: string, probe: () => T | undefined | Promise<T | undefined>, timeoutMs = 15000): Promise<T> {
    const deadline = Date.now() + timeoutMs;
    for (;;) {
        const value = await probe();
        if (value !== undefined) {
            return value;
        }
        if (Date.now() > deadline) {
            throw new Error(`timed out waiting for ${what}`);
        }
        await new Promise(resolve => setTimeout(resolve, 50));
    }
}

async function open(name: string): Promise<vscode.TextDocument> {
    const document = await vscode.workspace.openTextDocument(file(name));
    await vscode.window.showTextDocument(document);
    return document;
}

function hoverText(hovers: vscode.Hover[]): string {
    return hovers
        .flatMap(hover => hover.contents)
        .map(content => (typeof content === 'string' ? content : content.value))
        .join('\n');
}

// Keep the older server contracts executable when the provider is available.
type Provider = 'cpl.exec' | 'cpl.import' | 'typeDefinitionProvider' | 'codeLensProvider' | 'callHierarchyProvider';
const tests: [string, () => Promise<void>, Provider?][] = [
    [
        'the shared key cases agree on text and caret',
        async () => {
            const fixtures = require(path.resolve(__dirname, '../../../../../tests/keys/cases.cjs'));
            const command = vscode.commands.executeCommand;
            const differences: string[] = [];
            const passed: string[] = [];
            const rows = fixtures.cases();
            const position = ({ text, at }: { text: string; at: number }) => {
                const lines = text.slice(0, at).split('\n');
                return new vscode.Position(lines.length - 1, lines[lines.length - 1].length);
            };
            for (const row of rows) {
                const document = await vscode.workspace.openTextDocument({ language: 'cp', content: row.start.text });
                const editor = await vscode.window.showTextDocument(document);
                editor.options = { tabSize: 4, insertSpaces: true };
                const at = position(row.start);
                editor.selection = new vscode.Selection(at, at);
                for (const key of row.keys) {
                    if (key === 'Backspace') await command('deleteLeft');
                    else await command('type', { text: key === 'Enter' ? '\n' : key });
                }
                await until(row.cell, () =>
                    document.getText().replaceAll('\r\n', '\n') === row.then.text &&
                    vscode.window.activeTextEditor === editor &&
                    editor.selection.isEmpty && editor.selection.active.isEqual(position(row.then))
                        ? true : undefined, 1000,
                ).then(() => passed.push(row.cell), () => {
                    const got = { text: document.getText(), at: document.offsetAt(editor.selection.active) };
                    differences.push(`${row.cell}: ${JSON.stringify(got)} vs ${JSON.stringify(row.then)}`);
                });
                await command('workbench.action.revertAndCloseActiveEditor');
            }
            console.log(`VS Code keys: ${rows.length - differences.length}/${rows.length}`);
            console.log("VS Code cells " + JSON.stringify(passed));
            assert.deepEqual(differences, []);
        },
    ],
    [
        'a .cp file is a cp document and starts the server',
        async () => {
            const document = await open('d.cp');
            assert.equal(document.languageId, 'cp');
            // The server answers hover once it is up; a clean file has no diagnostics.
            const text = await until('hover from cpl lsp', async () => {
                const hovers = await vscode.commands.executeCommand<vscode.Hover[]>(
                    'vscode.executeHoverProvider',
                    document.uri,
                    new vscode.Position(5, 5),
                );
                return hovers.length > 0 ? hoverText(hovers) : undefined;
            });
            assert.match(text, /```cpl\nvar pre\n```\s+`\[Cut<I>\]Int`/);
            assert.deepEqual(vscode.languages.getDiagnostics(document.uri), []);
        },
    ],
    [
        'diagnostics arrive with their code, and the quick fix repairs the file',
        async () => {
            const document = await open('broken.cp');
            const [diagnostic] = await until('diagnostics', () => {
                const found = vscode.languages.getDiagnostics(document.uri);
                return found.length > 0 ? found : undefined;
            });
            // The code links to its page on the site, as the server sends it.
            const code = diagnostic.code as { value: string; target: vscode.Uri };
            assert.equal(code.value, 'E0101');
            assert.equal(code.target.toString(), 'https://cp-lang.org/errors/E0101');
            assert.equal(diagnostic.source, 'cpl');
            assert.equal(diagnostic.severity, vscode.DiagnosticSeverity.Error);
            assert.equal(diagnostic.range.start.line, 3);
            assert.match(diagnostic.message, /never closed/);
            assert.equal(diagnostic.relatedInformation?.[0].message, 'a new statement starts here');

            const actions = await vscode.commands.executeCommand<vscode.CodeAction[]>(
                'vscode.executeCodeActionProvider',
                document.uri,
                diagnostic.range,
                vscode.CodeActionKind.QuickFix.value,
            );
            const fix = actions.find(action => action.title === 'insert `)`');
            assert.ok(fix?.edit, `no quick fix among ${actions.map(action => action.title).join(', ')}`);
            assert.ok(await vscode.workspace.applyEdit(fix.edit));
            assert.equal(document.lineAt(3).text, 'let s = sum(dist[v] for v in V)');
            await until('the diagnostic to clear', () =>
                vscode.languages.getDiagnostics(document.uri).length === 0 ? true : undefined,
            );
        },
    ],
    [
        'go to definition and the outline come from the server',
        async () => {
            const document = await open('d.cp');
            const use = document.positionAt(document.getText().indexOf('pre[hi.r]'));
            const locations = await vscode.commands.executeCommand<vscode.Location[]>(
                'vscode.executeDefinitionProvider',
                document.uri,
                use,
            );
            assert.equal(locations[0].range.start.line, 5);
            const symbols = await vscode.commands.executeCommand<vscode.DocumentSymbol[]>(
                'vscode.executeDocumentSymbolProvider',
                document.uri,
            );
            const names = symbols.map(symbol => symbol.name);
            for (const name of ['I', 'count', 'count_brute']) {
                assert.ok(names.includes(name), `no \`${name}\` in the outline: ${names.join(', ')}`);
            }
        },
    ],
    [
        'type definition, implementations, call hierarchy and range format come from the server',
        async () => {
            const document = await open('nav.cp');
            const at = (text: string, delta = 0) => document.positionAt(document.getText().indexOf(text) + delta);
            const types = await until('a type definition', async () => {
                const got = await vscode.commands.executeCommand<vscode.Location[]>(
                    'vscode.executeTypeDefinitionProvider',
                    document.uri,
                    at('r.twice'),
                );
                return got && got.length > 0 ? got : undefined;
            });
            assert.equal(types[0].range.start.line, 0);
            const impls = await vscode.commands.executeCommand<vscode.Location[]>(
                'vscode.executeImplementationProvider',
                document.uri,
                at('Road', 1),
            );
            assert.deepEqual(impls.map(impl => impl.range.start.line), [2], JSON.stringify(impls));
            const items = await vscode.commands.executeCommand<vscode.CallHierarchyItem[]>(
                'vscode.prepareCallHierarchy',
                document.uri,
                at('far', 1),
            );
            assert.equal(items[0]?.name, 'far');
            const incoming = await vscode.commands.executeCommand<vscode.CallHierarchyIncomingCall[]>(
                'vscode.provideIncomingCalls',
                items[0],
            );
            assert.equal(incoming.length, 1);
            const edits = await vscode.commands.executeCommand<vscode.TextEdit[]>(
                'vscode.executeFormatRangeProvider',
                document.uri,
                new vscode.Range(5, 0, 5, 5),
                { tabSize: 4, insertSpaces: true },
            );
            const edit = new vscode.WorkspaceEdit();
            edit.set(document.uri, edits);
            assert.ok(await vscode.workspace.applyEdit(edit));
            assert.equal(document.lineAt(5).text, 'print(far(Road(to: 3)))');
            await vscode.commands.executeCommand('workbench.action.files.revert');
        },
        'typeDefinitionProvider',
    ],
    [
        'formatting comes from cpl fmt through the server',
        async () => {
            const document = await open('messy.cp');
            const edits = await until('format edits from cpl lsp', async () => {
                const got = await vscode.commands.executeCommand<vscode.TextEdit[]>(
                    'vscode.executeFormatDocumentProvider',
                    document.uri,
                    { tabSize: 4, insertSpaces: true },
                );
                return got && got.length > 0 ? got : undefined;
            });
            const edit = new vscode.WorkspaceEdit();
            edit.set(document.uri, edits);
            assert.ok(await vscode.workspace.applyEdit(edit));
            // A Windows checkout has CRLF line ends, which `cpl fmt` keeps.
            assert.equal(document.getText().replace(/\r\n/g, '\n'), 'let x = 1\nprint(x)\n');
        },
    ],
    [
        'add a test writes the next case and runs it',
        async () => {
            const document = await open('add.cp');
            const added = await vscode.commands.executeCommand<boolean>('cp.addTest', document.uri, '4', '8');
            const tests = file('add.tests').fsPath;
            if (!added) {
                // Say why: what `cpl test --add` itself gives, and how long it takes.
                const held = fs.existsSync(tests) ? fs.readdirSync(tests).join(', ') || 'nothing' : 'nothing yet';
                const start = Date.now();
                const direct = spawnSync(process.env.CPL_REAL!, ['test', document.uri.fsPath, '--add', '-'], {
                    cwd: path.dirname(document.uri.fsPath),
                    input: '4\n',
                    encoding: 'utf8',
                });
                assert.fail(
                    `add.tests held ${held}; \`cpl test --add -\` gives ${direct.status} in ${Date.now() - start} ms: ${direct.stdout}${direct.stderr}`,
                );
            }
            assert.equal(fs.readFileSync(file('add.tests/1.in').fsPath, 'utf8'), '4\n');
            assert.equal(fs.readFileSync(file('add.tests/1.out').fsPath, 'utf8'), '8\n');
        },
        'cpl.exec',
    ],
    [
        'import a problem takes what Competitive Companion sends',
        async () => {
            await vscode.workspace.getConfiguration('cp').update('companion.port', 10071, vscode.ConfigurationTarget.Global);
            const document = await open('add.cp');
            await vscode.commands.executeCommand('cp.importProblem', path.dirname(document.uri.fsPath));
            const problem = JSON.stringify({
                name: 'B. Twice',
                group: 'Codeforces Round',
                url: 'https://codeforces.com/problemset/problem/1/B',
                memoryLimit: 256,
                timeLimit: 1000,
                tests: [{ input: '2\n', output: '4\n' }],
                testType: 'single',
                input: { type: 'stdin' },
                output: { type: 'stdout' },
            });
            await until('the listener to take the problem', async () => {
                try {
                    const response = await fetch('http://127.0.0.1:10071/', { method: 'POST', body: problem });
                    return response.ok || response.status < 500 ? true : undefined;
                } catch {
                    return undefined;
                }
            });
            await until('b.cp and its sample', () => (fs.existsSync(file('b.tests/1.out').fsPath) ? true : undefined));
            assert.match(fs.readFileSync(file('b.cp').fsPath, 'utf8'), /B\. Twice/);
        },
        'cpl.import',
    ],
    [
        'the Stress command saves a failing case that Run All Samples reruns',
        async () => {
            // The debugger's knapsack demo, with its planted bug: stress against its `@alt(program)`.
            const demo = path.resolve(__dirname, '../../../../../examples/debugging/knapsack.cp');
            const planted = fs.readFileSync(demo, 'utf8');
            assert.ok(planted.includes('for c in 0..=cap:'));
            fs.writeFileSync(file('k.cp').fsPath, planted);
            const document = await open('k.cp');
            const lenses = await vscode.commands.executeCommand<vscode.CodeLens[]>(
                'vscode.executeCodeLensProvider',
                document.uri,
            );
            assert.ok(lenses.some(lens => lens.command?.title === 'Stress'), 'no Stress lens');
            await vscode.commands.executeCommand('cp.stress', document.uri);
            const saved = await until(
                'the saved failing case',
                () => {
                    const dir = file('k.tests').fsPath;
                    const names = fs.existsSync(dir) ? fs.readdirSync(dir).filter(n => /^stress-\d+\.in$/.test(n)) : [];
                    return names.length > 0 ? names : undefined;
                },
                60000,
            );
            assert.equal(saved.length, 1);
            await vscode.commands.executeCommand('cp.runAllSamples', document.uri);
            fs.writeFileSync(file('k.cp').fsPath, planted.replace('for c in 0..=cap:', 'for c in (0..=cap).rev:'));
            await vscode.commands.executeCommand('workbench.action.files.revert');
            await vscode.commands.executeCommand('cp.runAllSamples', document.uri);
            await vscode.commands.executeCommand('cp.stress', document.uri);
        },
        'cpl.exec',
    ],
    [
        'the debugger steps back to where the last step came from',
        async () => {
            fs.writeFileSync(file('tt.cp').fsPath, 'var s = 0\nfor i in 0..3:\n    s += i\nprint(s)\n');
            await open('tt.cp');
            let stops = 0;
            const tracker = vscode.debug.registerDebugAdapterTrackerFactory('cp', {
                createDebugAdapterTracker: () => ({
                    onDidSendMessage: (m: { type?: string; event?: string }) => {
                        if (m.type === 'event' && m.event === 'stopped') stops++;
                    },
                }),
            });
            try {
                const started = await vscode.debug.startDebugging(vscode.workspace.workspaceFolders![0], {
                    type: 'cp',
                    request: 'launch',
                    name: 'time travel',
                    program: file('tt.cp').fsPath,
                    stopOnEntry: true,
                });
                assert.ok(started, 'the cp debug session did not start');
                const session = await until('the debug session', () => vscode.debug.activeDebugSession);
                const after = async (command: string) => {
                    // The entry stop can come before startDebugging resolves.
                    const before = command === 'launch' ? 0 : stops;
                    if (command !== 'launch') await session.customRequest(command, { threadId: 1 });
                    await until(`a stop after ${command}`, () => (stops > before ? true : undefined), 20000);
                    const trace = await session.customRequest('stackTrace', { threadId: 1 });
                    return trace.stackFrames[0].line as number;
                };
                await after('launch');
                const first = await after('next');
                const second = await after('next');
                assert.notEqual(first, second, `two steps stayed on line ${first}`);
                assert.equal(await after('stepBack'), first);
            } finally {
                tracker.dispose();
                await vscode.debug.stopDebugging();
            }
        },
        'cpl.exec',
    ],
    [
        'completion shows a solved local type at its use and offers memo as a snippet',
        async () => {
            const document = await open('d.cp');
            const complete = (at: vscode.Position) => vscode.commands.executeCommand<vscode.CompletionList>(
                'vscode.executeCompletionItemProvider', document.uri, at,
            );
            const label = (item: vscode.CompletionItem) =>
                typeof item.label === 'string' ? item.label : item.label.label;
            const use = document.positionAt(document.getText().indexOf('pre[hi.r]'));
            const locals = await complete(use);
            const pre = locals.items.find(item => label(item) === 'pre' && item.detail?.includes('[Cut<I>]Int'));
            assert.ok(pre, 'expected pre with its inferred domain');
            const editor = vscode.window.activeTextEditor!;
            const end = document.lineAt(document.lineCount - 1).range.end;
            await editor.edit(edit => edit.insert(end, '\n@'));
            try {
                const decorators = await complete(document.lineAt(document.lineCount - 1).range.end);
                const memo = decorators.items.find(item => label(item) === '@memo');
                assert.ok(memo?.insertText instanceof vscode.SnippetString);
                assert.match(memo.insertText.value, /array,map/);
            } finally {
                await vscode.commands.executeCommand('workbench.action.files.revert');
            }
        },
    ],
    [
        'references, rename and parameter help reach the active CP document',
        async () => {
            const document = await open('nav.cp');
            const at = (text: string) => document.positionAt(document.getText().indexOf(text));
            const refs = await vscode.commands.executeCommand<vscode.Location[]>(
                'vscode.executeReferenceProvider', document.uri, at('far(r'),
            );
            assert.ok(refs.some(ref => ref.range.start.line === 5));
            const rename = await vscode.commands.executeCommand<vscode.WorkspaceEdit>(
                'vscode.executeDocumentRenameProvider', document.uri, at('far(r'), 'distance',
            );
            assert.deepEqual(rename.get(document.uri).map(edit => edit.newText), ['distance', 'distance']);
            const help = await vscode.commands.executeCommand<vscode.SignatureHelp>(
                'vscode.executeSignatureHelpProvider', document.uri, at('Road(to:'),
            );
            assert.match(help.signatures[help.activeSignature].label, /far\(r: Road\)/);
        },
    ],
    [
        'folds, highlights, prepare rename and semantic tokens follow the same document',
        async () => {
            const document = await open('nav.cp');
            const api = await extension().activate();
            const textDocument = { uri: document.uri.toString() };
            const position = document.positionAt(document.getText().indexOf('far(r'));
            const folds = await api.request('textDocument/foldingRange', { textDocument }) as { startLine: number }[];
            assert.deepEqual(folds.map(range => range.startLine), [0, 2]);
            const highlights = await api.request('textDocument/documentHighlight', { textDocument, position }) as vscode.DocumentHighlight[];
            assert.deepEqual(highlights.map(hit => hit.range.start.line), [4, 5]);
            const rename = await api.request('textDocument/prepareRename', { textDocument, position }) as { placeholder: string };
            assert.equal(rename.placeholder, 'far');
            const tokens = await api.request('textDocument/semanticTokens/full', { textDocument }) as { data: number[] };
            assert.ok(tokens.data.length > 0);
            assert.equal(tokens.data.length % 5, 0);
        },
    ],
    [
        'inlay hints from the server annotate declared domain loops',
        async () => {
            const document = await open('d.cp');
            const range = new vscode.Range(0, 0, document.lineCount - 1, 0);
            const hints = await vscode.commands.executeCommand<vscode.InlayHint[]>(
                'vscode.executeInlayHintProvider',
                document.uri,
                range,
            );
            assert.ok(
                hints.some(hint => (typeof hint.label === 'string' ? hint.label : '') === ': I'),
                `expected domain loop inlay hint \`: I\`, got ${JSON.stringify(hints.map(h => h.label))}`,
            );
        },
    ],
    [
        'lenses sit above the file, its samples and its bruted part',
        async () => {
            const document = await open('d.cp');
            const lenses = await vscode.commands.executeCommand<vscode.CodeLens[]>(
                'vscode.executeCodeLensProvider',
                document.uri,
            );
            assert.deepEqual(
                lenses.map(lens => [lens.range.start.line, lens.command?.title, lens.command?.command]),
                [
                    [0, 'Run on i1', 'cpl.exec'],
                    [0, 'Run on all 2 samples', 'cpl.exec'],
                    [0, 'Trace on i1', 'cpl.exec'],
                    [0, 'Stress', 'cpl.exec'],
                    [0, 'Memory: bounds allow 3.2 MB of 256 MB on generic', 'cpl.exec'],
                    [8, 'Stress against count_brute', 'cpl.exec'],
                    [8, 'Trace', 'cpl.exec'],
                    [17, 'Trace', 'cpl.exec'],
                ],
            );
        },
        'codeLensProvider',
    ],
    [
        "the server's memory lens shows next to the extension's own",
        async () => {
            const document = await open('memory.cp');
            const lenses = await until('the memory lens', async () => {
                const all = await vscode.commands.executeCommand<vscode.CodeLens[]>(
                    'vscode.executeCodeLensProvider',
                    document.uri,
                );
                return all.some(lens => lens.command?.title.startsWith('Memory')) ? all : undefined;
            });
            const memory = lenses.find(lens => lens.command?.title.startsWith('Memory'))!.command!;
            assert.equal(memory.title, 'Memory: bounds allow 1.6 MB of 256 MB on codeforces');
            // The server may spell a Windows path `c:/...`.
            const [command, file] = memory.arguments ?? [];
            assert.deepEqual([command, vscode.Uri.file(file).fsPath], ['judges', document.uri.fsPath]);
            assert.ok((await vscode.commands.getCommands(true)).includes('cpl.exec'));
        },
        'codeLensProvider',
    ],
    [
        'run, stress and trace finish cleanly while cpl has no back end',
        async () => {
            const document = await open('d.cp');
            // The real `cpl run` exits 3 ("not built yet"); the commands must report that, not throw.
            await vscode.commands.executeCommand('cp.runAllSamples', document.uri);
            await vscode.commands.executeCommand('cp.stress', document.uri, 'count');
        },
        'cpl.exec',
    ],
    [
        'run, stress and trace work against a cpl that answers them',
        async () => {
            if (process.platform === 'win32') {
                return; // The stub is a `#!` script, which Windows can't start.
            }
            const config = vscode.workspace.getConfiguration('cp');
            await config.update('server.path', process.env.CPL_STUB, vscode.ConfigurationTarget.Workspace);
            const document = await open('d.cp');
            // The new server.path restarts the server, which lenses the file once it is back.
            const lenses = await until('the trace lens', async () => {
                const found = await vscode.commands.executeCommand<vscode.CodeLens[]>(
                    'vscode.executeCodeLensProvider',
                    document.uri,
                );
                return found?.some(lens => lens.command?.title === 'Trace on i1') ? found : undefined;
            });
            // Run each lens exactly as a click would.
            for (const lens of lenses) {
                await vscode.commands.executeCommand(lens.command!.command, ...(lens.command!.arguments ?? []));
            }
            await until('the trace panel', () =>
                vscode.window.tabGroups.all
                    .flatMap(group => group.tabs)
                    .some(tab => tab.label === `Trace: ${path.basename(document.uri.fsPath)}`)
                    ? true
                    : undefined,
            );
            // A second trace of the same file reuses its panel.
            const trace = lenses.find(lens => lens.command?.title === 'Trace on i1')!.command!;
            await vscode.commands.executeCommand(trace.command, ...(trace.arguments ?? []));
            // The last panel's tab closes after the new one opens, so wait for it to go.
            await until('one trace panel', () =>
                vscode.window.tabGroups.all
                    .flatMap(group => group.tabs)
                    .filter(tab => tab.label === `Trace: ${path.basename(document.uri.fsPath)}`).length === 1
                    ? true
                    : undefined,
            );
        },
        'cpl.exec',
    ],
    [
        'the server answers the shared editor request matrix through the extension',
        async () => {
            type Matrix = {
                files: Record<string, string>;
                requests: { method: string; params: Record<string, unknown>; expect: string[] }[];
            };
            const api = await extension().activate();
            const data: Matrix & { legacy: Matrix } = JSON.parse(
                fs.readFileSync(path.resolve(__dirname, '../../../../lsp-matrix.json'), 'utf8'),
            );
            const matrix = api.capabilities.executeCommandProvider?.commands.includes('cpl.exec') ? data.legacy : data;
            const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cpl-matrix-'));
            for (const [name, body] of Object.entries(matrix.files)) {
                fs.writeFileSync(path.join(dir, name), body);
            }
            const main = vscode.Uri.file(path.join(dir, 'main.cp'));
            await vscode.window.showTextDocument(await vscode.workspace.openTextDocument(main));
            const results: Record<string, unknown> = {};
            const earlier = (value: unknown): unknown => {
                if (typeof value === 'string' && value.startsWith('$result:')) {
                    const rest = value.slice('$result:'.length);
                    const cut = rest.lastIndexOf(':');
                    const found = results[rest.slice(0, cut)] as Record<string, unknown>;
                    return found[rest.slice(cut + 1)];
                }
                if (value && typeof value === 'object' && !Array.isArray(value)) {
                    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, earlier(v)]));
                }
                return value;
            };
            for (const { method, params, expect } of matrix.requests) {
                const full = { textDocument: { uri: main.toString() }, ...(earlier(params) as object) };
                // The first replies may come before the server has read the file.
                const got = await until(`${method} with ${expect.join(', ')}`, async () => {
                    const result = await api.request(method, full);
                    const text = JSON.stringify(result ?? null);
                    return expect.every(want => text.includes(want)) ? result : undefined;
                });
                results[method] = got;
            }
            await vscode.commands.executeCommand('workbench.action.closeActiveEditor');
        },
    ],
];

export async function run(): Promise<void> {
    // The fixture workspace has no `cpl` of its own; point the extension at the one under test.
    await vscode.workspace
        .getConfiguration('cp')
        .update('server.path', process.env.CPL_REAL, vscode.ConfigurationTarget.Workspace);
    // A cold CI runner can take seconds to check before `cpl` runs anything.
    await vscode.workspace.getConfiguration('cp').update('run.timeoutMs', 60000, vscode.ConfigurationTarget.Workspace);
    const failed: string[] = [];
    await open('d.cp');
    const api = await extension().activate();
    const { capabilities } = api;
    const advertised = (provider: Provider) => provider === 'cpl.exec' || provider === 'cpl.import'
        ? capabilities.executeCommandProvider?.commands.includes(provider)
        : capabilities[provider];
    let ran = 0;
    let skipped = 0;
    for (const [name, test, provider] of tests) {
        // `CP_TEST=<part of a name>` runs only the matching tests.
        if (process.env.CP_TEST && !name.includes(process.env.CP_TEST)) {
            continue;
        }
        if (provider && !advertised(provider)) {
            console.log(`skip - ${name} (server does not advertise ${provider})`);
            skipped++;
            continue;
        }
        ran++;
        try {
            await test();
            console.log(`ok - ${name}`);
        } catch (error) {
            failed.push(name);
            console.error(`not ok - ${name}\n${error instanceof Error ? error.stack : error}`);
        }
        // Each test starts clean: a debug session left stopped would add Replay lenses to the next.
        await vscode.debug.stopDebugging();
        await until('no debug session', () => (vscode.debug.activeDebugSession ? undefined : true));
    }
    assert.ok(ran > 0, 'no integration tests selected');
    console.log(`${ran - failed.length} of ${ran} integration tests passed, ${skipped} skipped`);
    if (failed.length > 0) {
        throw new Error(`failed: ${failed.join('; ')}`);
    }
}
