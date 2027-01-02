// Exercise the actual loader and both workers without installing a browser.
// Run in a disposable process so even a hung or crashing compiler is bounded.
import { isMainThread, parentPort, Worker, workerData } from 'node:worker_threads';
import { pathToFileURL } from 'node:url';
import { join } from 'node:path';

if (!isMainThread) {
  globalThis.self = { postMessage: (data) => parentPort.postMessage(data) };
  await import(workerData);
  parentPort.on('message', (data) => self.onmessage({ data }));
} else {
  globalThis.Worker = class extends Worker {
    constructor(url) {
      super(new URL(import.meta.url), { workerData: url.href });
      this.on('message', (data) => this.onmessage({ data }));
    }
  };
  const shim = await import(pathToFileURL(join(process.argv[2], 'cpl.js')));
  const language = shim.spawnLanguage();
  const textDocument = { uri: 'file:///preview.cp' };
  const source = 'let   n = 4\nprint(n)\n';
  const formatted = new Promise((resolve, reject) => {
    language.onPanic((message) => reject(new Error(message)));
    language.onMessages((messages) => {
      for (const message of messages) {
        if (message.error) reject(new Error(message.error.message));
        if (message.id === 2) resolve(message.result);
      }
    });
  });
  function send(method, params, id) {
    language.send({ jsonrpc: '2.0', method, params, id });
  }
  send('initialize', { capabilities: {} }, 1);
  send('initialized', {});
  send('textDocument/didOpen', { textDocument: { ...textDocument, languageId: 'cpl', version: 1, text: source } });
  send('textDocument/formatting', { textDocument, options: { tabSize: 4, insertSpaces: true } }, 2);
  const [edits, run] = await Promise.all([formatted, shim.run(source).result]);
  if (!edits?.length || run.kind !== 'ran' || run.stdout.trim() !== '4')
    throw new Error('preview compiler failed Format or Run');
  console.log('dev:play: Format and Run passed');
  process.exit(0);
}
