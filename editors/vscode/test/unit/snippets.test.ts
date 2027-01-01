// Every shipped template must tokenize and work with the current compiler.
import * as assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import * as fs from 'node:fs';
import * as os from 'node:os';
import * as path from 'node:path';
import { test } from 'node:test';
import { EXTENSION_ROOT, tokenize } from './grammar';

interface SnippetEntry {
    prefix: string | string[];
    body: string[];
    description: string;
}

const SNIPPETS_PATH = path.resolve(__dirname, '../../../snippets/cp.json');
const snippets: Record<string, SnippetEntry> = JSON.parse(fs.readFileSync(SNIPPETS_PATH, 'utf8'));

/** Expands VS Code snippet tabstops like `${1:dp}` and `${4|a,b|}` into plain CP Lang code. */
function expandSnippet(body: readonly string[]): string {
    return body
        .join('\n')
        .replace(/\$\{\d+\|([^|,}]*)[^}]*\}/g, '$1')
        .replace(/\$\{\d+:([^}]*)\}/g, '$1')
        .replace(/\$\{\d+\}/g, '')
        .replace(/\$\d+/g, '');
}

test('snippets/cp.json includes all required edition 0.3 contest snippets', () => {
    const allPrefixes = new Set(
        Object.values(snippets).flatMap(entry => (Array.isArray(entry.prefix) ? entry.prefix : [entry.prefix])),
    );
    for (const required of [
        'memo',
        '@!multitest',
        'multitest',
        '@alt',
        'first_true',
        'compress',
        'segtree',
        'segtree-monoid',
        'Monoid',
        'lazysegtree',
        'lazysegtree-action',
        'Action',
        'rooted',
        'tropical',
        'checker',
        'interactor',
        'stress',
        'while let',
        'if let',
        'ifconst',
        'unchecked',
    ]) {
        assert.ok(allPrefixes.has(required), `missing required snippet prefix: ${required}`);
    }
});

test('every contest template compiles with its defaults and surrounding problem data', async () => {
    const { compiler } = require(path.join(EXTENSION_ROOT, 'scripts', 'language-data.js'));
    const cpl = await compiler();
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'cp-snippets-'));
    const covered = new Set<SnippetEntry>();
    const array = 'domain V = 0..3\nlet a: [V]Int = [2, 3, 7]';
    const bounds = 'let lo = 0\nlet hi = 7\n';
    const update = 'st.apply(1..=2, 3)\nprint(st.fold(0..=2))';

    interface Example {
        setup?: string;
        cursor?: string;
        after?: string;
        input?: string;
        output?: string;
    }

    // Declarations for a judge or an oracle are checked, not executed by cpl run.
    function example(prefix: string, { setup = '', cursor = '', after = '', input = '', output }: Example) {
        const entry = Object.values(snippets).find(s => [s.prefix].flat().includes(prefix));
        assert.ok(entry, prefix);
        covered.add(entry);
        const body = expandSnippet(entry.body.map(line => line.replace('${0}', cursor)));
        const file = path.join(dir, prefix + '.cp');
        fs.writeFileSync(file, [setup, body, after, ''].join('\n'));
        const command = output === undefined ? 'check' : 'run';
        const result = execFileSync(cpl, [command, file], { encoding: 'utf8', input });
        if (output !== undefined) assert.equal(result.trim().replace(/\r\n/g, '\n'), output, prefix);
    }

    try {
        example('memo', { setup: array, cursor: 'a[i]', after: 'print(dp(1))', output: '3' });
        example('first_true', {
            setup: bounds + 'fn ok(x: Int) -> Bool = x >= 3', after: 'print(ans ?? -1)', output: '3',
        });
        example('last_true', {
            setup: bounds + 'fn ok(x: Int) -> Bool = x <= 4', after: 'print(ans ?? -1)', output: '4',
        });
        example('dijkstra', { setup: 'domain V = 0..2\nlet u = V(0)\nlet v = V(1)\nlet w = 7', output: '7' });
        example('compress', { setup: 'let vals = [8, 3, 8]', cursor: 'print(v)', output: '3\n8' });
        example('segtree', { setup: array, cursor: 'print(st.fold(1..=2))', output: '10' });
        example('segtree-monoid', {
            setup: array + '\ntype Node = Int\nlet id = 0\nfn merge(x: Int, y: Int) -> Int = x + y',
            cursor: 'print(st.fold(1..=2))', output: '10',
        });
        example('lazysegtree', { setup: array, cursor: update, output: '18' });
        example('lazysegtree-action', {
            setup: [array, 'let id = 0', 'fn compose(x: Int, y: Int) -> Int = x + y',
                'fn apply(x: Int, v: Int, n: Int) -> Int = v + x * n'].join('\n'),
            cursor: update, output: '18',
        });
        example('sparsetable', { setup: array, cursor: 'print(rmq.fold(1..=2))', output: '3' });
        example('hld', {
            setup: array + '\nlet g: [V]List<V> = [[2], [2], [0, 1]]',
            cursor: 'print(t.fold_path(0, 1, st))\nprint(st.fold(t.sub(2)))', output: '12\n10',
        });
        example('dsu', {
            setup: array, cursor: 'dsu.unite(0, 1)\nprint(dsu.components)',
            after: 'print(dsu.components)', output: '2\n3',
        });
        example('touched', { setup: array + '\nlet u = V(1)', cursor: 'if not seen[u]: print(1)', output: '1' });
        example('small-to-large', {
            setup: 'var dst = [1]\nvar src = [3, 4]', cursor: 'dst.push(x)', after: 'print(dst)', output: '3 4 1',
        });
        example('mod', { cursor: 'print(comb.choose(5, 2))', output: '10' });
        example('multitest', { cursor: 'print(a)', input: '2\n2\n1 2\n1\n4\n', output: '1 2\n4' });
        example('generator', { output: '4\n9 2 7 8' });
        example('alt', { cursor: 'print(1)' });
        example('stress', { cursor: 'print(a)' });
        example('checker', { setup: 'fn ok(n: Int) -> Bool = n > 0' });
        example('interactor', {});
        example('whilelet', { setup: 'var xs = [0, 4]', cursor: 'print(x)', output: '4' });
        example('iflet', { setup: 'let opt: ?Int = 4', cursor: 'print(x)', output: '4' });
        example('ifconst', { cursor: 'print(4)', output: '4' });
        example('unchecked', {
            setup: 'var total = 0\nlet a = [4]\nlet i = 0', after: 'print(total)', output: '4',
        });
        for (const [name, entry] of Object.entries(snippets)) {
            assert.ok(covered.has(entry), `missing compiler example for ${name}`);
        }
    } finally {
        fs.rmSync(dir, { recursive: true, force: true });
    }
});

test('every snippet is well-formed, free of stale v1/v2.1 tokens, and tokenizes cleanly', async () => {
    const stalePattern = /\b(Float|I32|U8|ModR|INF|protocol|static|yields|requires|ensures|defer|assume|where|inline|lend|absorb)\b|for\s+mut\b/;
    for (const [name, entry] of Object.entries(snippets)) {
        assert.ok(Array.isArray(entry.body) && entry.body.length > 0, `empty body in snippet "${name}"`);
        assert.ok(typeof entry.description === 'string' && entry.description.length > 0, `missing description in "${name}"`);
        const code = expandSnippet(entry.body);
        assert.ok(!stalePattern.test(code), `stale v1/v2.1 token in snippet "${name}":\n${code}`);
        const lines = await tokenize(code);
        for (const row of lines) {
            for (const token of row) {
                assert.ok(
                    !token.scopes.some(scope => scope.startsWith('invalid.')),
                    `invalid scope in snippet "${name}" on \`${token.text}\``,
                );
            }
        }
    }
});
