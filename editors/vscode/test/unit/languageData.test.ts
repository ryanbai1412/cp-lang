// The extension's word lists must match edition 0.3,
// the one the server checks against: the compiler's prelude, `std/*.cp`
// and `std/prelude.cp`, with zero stale v1/v2.1/v0.2 tokens.

import * as assert from 'node:assert/strict';
import * as fs from 'node:fs';
import * as path from 'node:path';
import { test } from 'node:test';
import {
    CONTESTANT_KEYWORDS,
    CONTEXTUAL_KEYWORDS,
    DECORATORS,
    FILE_DIRECTIVES,
    KEYWORDS,
    LIBRARY_KEYWORDS,
    BUILTIN_VALUES,
    PRELUDE_CONSTANTS,
    STDLIB_CONSTANTS,
    PRELUDE_TYPES,
    PRELUDE_VALUES,
    STDLIB_TYPES,
    STDLIB_VALUES,
} from '../../src/languageData';
import { EXTENSION_ROOT, REPO_ROOT, scopesOf, tokenize } from './grammar';

function sorted(names: Iterable<string>): string[] {
    return [...names].sort();
}

const STALE_V1_KEYWORDS = [
    'by', 'with', 'static', 'protocol', 'decorator',
    'requires', 'ensures', 'pure', 'undo', 'loop', 'pool', 'step', 'into',
];

const REMOVED_V21_KEYWORDS = ['defer', 'assume', 'where', 'inline', 'lend'];

const STALE_V1_TYPES = ['Float', 'I32', 'U8', 'I64', 'U32', 'ModR'];

const REMOVED_V21_BUILTINS = [
    'bsearch_first_some', 'slide_until',
    'topo_prefix',
];

const REMOVED_V02_NAMES = ['LazySegTree', 'DualSegTree', 'bsearch_first', 'bsearch_last'];

const STALE_V1_DECORATORS = ['local', 'derive', 'once', 'wire', 'invariant', 'sample'];

test('keyword budget matches CP Lang (29 contestant + 4 library = 33)', () => {
    assert.equal(CONTESTANT_KEYWORDS.length, 29);
    assert.equal(LIBRARY_KEYWORDS.length, 4);
    assert.equal(KEYWORDS.length, 33);
    assert.equal(new Set(KEYWORDS).size, 33);
    for (const stale of [...STALE_V1_KEYWORDS, ...REMOVED_V21_KEYWORDS]) {
        assert.ok(!KEYWORDS.includes(stale), `stale/removed keyword in KEYWORDS: ${stale}`);
        assert.ok(!CONTEXTUAL_KEYWORDS.includes(stale), `stale/removed keyword in CONTEXTUAL_KEYWORDS: ${stale}`);
    }
});

test('contextual keywords are disjoint from reserved keywords', () => {
    const reserved = new Set(KEYWORDS);
    assert.deepEqual(CONTEXTUAL_KEYWORDS.filter(word => reserved.has(word)), []);
});

interface DocItem {
    name: string;
    kind: string;
    public: boolean;
    getter: boolean;
    free_form: boolean;
    members: DocItem[];
}

// Check the tables against the actual use lists, independently of the compiler's prelude flag.
function importedNames() {
    // As in StdIndexed, later imports of a bare name win (grid.step and seq.step).
    const names = new Map<string, string>();
    for (const file of ['prelude', 'core']) {
        const source = fs.readFileSync(path.join(REPO_ROOT, 'std', file + '.cp'), 'utf8');
        for (const [, pub, module, group] of source.matchAll(/^(pub )?use std\.(\w+)\.\{([^}]*)\}/gm)) {
            if (file === 'core' && !pub) continue;
            for (const name of group.split(',').map(s => s.trim()).filter(Boolean)) {
                names.set(name, module + '.' + name);
            }
        }
    }
    return new Set(names.values());
}

test('every prelude import and core export is in scope, including free-form methods', async () => {
    const { stdDoc } = require(path.join(EXTENSION_ROOT, 'scripts', 'language-data.js'));
    const { modules }: { modules: { name: string; items: DocItem[] }[] } = await stdDoc();
    const imports = importedNames();
    const types = new Set<string>();
    const preludeTypes = new Set<string>();
    const values = new Set<string>();
    const preludeValues = new Set<string>();
    const constants = new Set<string>();
    const preludeConstants = new Set<string>();
    const missing = new Set(imports);
    for (const module of modules) {
        for (const item of module.items.filter(i => i.public)) {
            for (const entry of [item, ...item.members.filter(m => m.free_form)]) {
                const { kind, name } = entry;
                const key = module.name + '.' + name;
                const imported = imports.has(key) ||
                    (entry.free_form && imports.has(module.name + '.' + item.name));
                missing.delete(key);
                if (name.startsWith('_') || /_of_(pairs|triples)$/.test(name)) continue;
                if (kind === 'builtin') {
                    preludeTypes.add(name);
                } else if (kind === 'fn') {
                    if (imported) preludeValues.add(name);
                    else if (!entry.getter) values.add(name);
                } else if (kind === 'const' || kind === 'context') {
                    (imported ? preludeConstants : constants).add(name);
                } else {
                    types.add(name);
                    if (imported) preludeTypes.add(name);
                }
            }
        }
    }
    assert.deepEqual(sorted(missing), [], 'missing from cpl doc');
    assert.deepEqual(PRELUDE_TYPES, sorted(preludeTypes));
    assert.deepEqual(STDLIB_TYPES, sorted(types));
    assert.deepEqual(BUILTIN_VALUES, []);
    assert.deepEqual(PRELUDE_VALUES, sorted(preludeValues));
    assert.deepEqual(STDLIB_VALUES, sorted(values));
    assert.deepEqual(PRELUDE_CONSTANTS, sorted(preludeConstants));
    assert.deepEqual(STDLIB_CONSTANTS, sorted(constants));
    assert.ok(PRELUDE_TYPES.includes('Int') && PRELUDE_TYPES.includes('List'));
    assert.ok(PRELUDE_VALUES.includes('sum') && PRELUDE_VALUES.includes('print'));
    assert.ok(PRELUDE_VALUES.includes('mean') && !STDLIB_VALUES.includes('mean'));
    assert.ok(STDLIB_VALUES.includes('odd_cycle') && !PRELUDE_VALUES.includes('odd_cycle'));
});

test('removed names stay out of the tables and decorators match the grammar', () => {
    for (const stale of STALE_V1_TYPES) {
        assert.ok(!PRELUDE_TYPES.includes(stale), `stale v1 type in PRELUDE_TYPES: ${stale}`);
        assert.ok(!STDLIB_TYPES.includes(stale), `stale v1 type in STDLIB_TYPES: ${stale}`);
    }
    for (const removed of REMOVED_V02_NAMES) {
        const tables = [...PRELUDE_TYPES, ...STDLIB_TYPES, ...PRELUDE_VALUES, ...STDLIB_VALUES];
        assert.ok(!tables.includes(removed), `v0.2 name in the tables: ${removed}`);
    }
    for (const removed of REMOVED_V21_BUILTINS) {
        assert.ok(!PRELUDE_VALUES.includes(removed), `removed v2.1 builtin in PRELUDE_VALUES: ${removed}`);
        assert.ok(!STDLIB_VALUES.includes(removed), `removed v2.1 builtin in STDLIB_VALUES: ${removed}`);
    }
    assert.deepEqual(
        sorted(FILE_DIRECTIVES.map(d => d.name)),
        ['interactive', 'multitest'],
    );
    const decoratorNames = DECORATORS.map(d => d.name);
    assert.deepEqual(
        sorted(decoratorNames),
        sorted(['memo', 'multitest', 'alt', 'tags', 'gen', 'check', 'interactor', 'grader', 'get', 'test', 'law']),
    );
    for (const stale of STALE_V1_DECORATORS) {
        assert.ok(!decoratorNames.includes(stale), `stale v1 decorator: @${stale}`);
    }
});

test('interpolated expressions use CP scopes, including inside nested strings', async () => {
    const line = 'print("expected {a} but got {names["key"] + 1}")';
    assert.ok((await scopesOf(line, 'a')).includes('variable.other.cp'));
    assert.ok((await scopesOf(line, '1')).includes('constant.numeric.cp'));
    assert.equal((await scopesOf(line, 'key')).at(-1), 'string.quoted.double.cp');
    const [literal, , next] = await tokenize('print("{{a}}", r"{b}")\nprint("{x\nlet y = 2');
    assert.ok(literal.every(token => !token.scopes.includes('meta.embedded.inline.cp')));
    assert.ok(next.find(token => token.text === 'let')?.scopes.includes('keyword.control.cp'));
    assert.ok(next.every(token => !token.scopes.includes('string.quoted.double.cp')));
});

test('the grammar gives every reserved word a keyword or literal scope', async () => {
    for (const word of KEYWORDS) {
        const scopes = await scopesOf(`x ${word} y`, word);
        assert.ok(
            scopes.some(scope => /^(keyword|constant\.language)\./.test(scope)),
            `\`${word}\` is scoped ${JSON.stringify(scopes)}`,
        );
    }
});
