import { expect, test } from 'vitest';
import { lspPool } from './cpl-lsp.mjs';

test('a server is replaced after its quota of programs, and still answers', async () => {
  const pool = lspPool(1, undefined, 2);
  try {
    const outs = [];
    for (const n of [1, 2, 3, 4, 5]) outs.push((await pool.run(`print(${n})`)).stdout);
    expect(outs).toEqual(['1\n', '2\n', '3\n', '4\n', '5\n']);
    expect(pool.started).toBe(3);
  } finally {
    pool.close();
  }
}, 120_000);
