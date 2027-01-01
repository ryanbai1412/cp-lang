import { expect, test } from 'vitest';
import { lspPool } from './cpl-lsp.mjs';

// Site CI supplies the native compiler used to build the reference.
test.runIf(process.env.CPL)('queued examples have separate scopes and recover after a timeout', async () => {
  const pool = lspPool(1);
  try {
    const replies = await Promise.all([
      pool.run('let x = 42\nprint(x)\n'),
      pool.run('print(x)\n'),
      pool.run('print(1)\n'),
      pool.run('var i = 0\nwhile true: i += 1\n', '', 1),
      pool.run('print(5)\n'),
    ]);
    expect(replies).toMatchObject([
      { kind: 'ran', stdout: '42\n' },
      { kind: 'diagnostics', diagnostics: [{ code: 'E0201' }] },
      { kind: 'ran', stdout: '1\n' },
      { kind: 'timeout' },
      { kind: 'ran', stdout: '5\n' },
    ]);
  } finally {
    pool.close();
  }
}, 30_000);
