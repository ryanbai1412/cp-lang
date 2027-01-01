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
import { REPO_ROOT, scopesOf, tokenize } from './grammar';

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

test('keyword budget matches CP Lang 0.2.2 (29 contestant + 4 library = 33)', () => {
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

/** The string literals from `from` to the next `end` in the compiler's prelude. */
function rustStrings(source: string, from: RegExp, end: string): string[] {
    const start = source.search(from);
    assert.ok(start >= 0, `no ${from} in crates/cpl-check/src/prelude.rs`);
    const body = source.slice(start, source.indexOf(end, start));
    return [...body.matchAll(/"([A-Za-z_][A-Za-z0-9_]*)"/g)].map(m => m[1]);
}

/** What edition 0.3 ships, read from the compiler and `std`. */
// A Windows checkout has CRLF line ends.
const readText = (file: string) => fs.readFileSync(file, 'utf8').replace(/\r\n/g, '\n');

function shipped() {
    const prelude = readText(path.join(REPO_ROOT, 'crates', 'cpl-check', 'src', 'prelude.rs'));
    const typeNames = rustStrings(prelude, /const TYPE_NAMES: &\[&str\] = &\[/, '];');
    const builtinValues = new Set([
        ...rustStrings(prelude, /pub fn value\(/, '\n}\n'),
        ...rustStrings(prelude, /pub const VALUE_NAMES: &\[&str\] = &\[/, '];'),
        ...typeNames,
    ]);
    const builtinTypes = new Set([...rustStrings(prelude, /pub fn ty\(/, '\n}\n'), ...typeNames]);
    const stdlib = path.join(REPO_ROOT, 'std');
    const imported = new Set<string>();
    for (const use of readText(path.join(stdlib, 'prelude.cp')).matchAll(/^use std\.\w+\.\{([^}]*)\}/gm)) {
        for (const name of use[1].split(',').map(name => name.trim()).filter(Boolean)) {
            imported.add(name);
        }
    }
    // A `@get` fn is read as a field (`'a'.upper`, `r.l`), so it is a name of its own only when
    // the prelude imports it.
    const declared = new Map<string, string>();
    for (const file of fs.readdirSync(stdlib).filter(name => name.endsWith('.cp'))) {
        let freeForm = false;
        for (const line of readText(path.join(stdlib, file)).split('\n')) {
            // A trait's `@free_form` member is called as a free fn (`prod(xs)`), so it is a fn name too.
            const member = freeForm && /^\s+fn ([A-Za-z_][A-Za-z0-9_]*)/.exec(line);
            freeForm = /^\s+@free_form\s*$/.test(line) || (freeForm && /^\s+@/.test(line));
            if (member && !member[1].startsWith('_') && !declared.has(member[1])) declared.set(member[1], 'fn');
            const decl = /^(?:@get )?pub (?:@get )?(?:@\w+ )*(fn|struct|enum|trait|type|const|domain|context) ([A-Za-z_][A-Za-z0-9_]*)/.exec(line);
            const getter = /^(?:@get )?pub @get |^@get pub /.test(line);
            // `<fn>_of_pairs`/`<fn>_of_triples` are what `T.fn(list)` resolves to, not names to type.
            // A `_` name is the stdlib's own helper, not one a contestant types.
            if (decl && !decl[2].startsWith('_') && (!getter || imported.has(decl[2])) && !/_of_(pairs|triples)$/.test(decl[2])) {
                declared.set(decl[2], decl[1]);
            }
        }
    }
    const kinds = (...wanted: string[]) =>
        [...declared].filter(([, kind]) => wanted.includes(kind)).map(([name]) => name);
    return {
        builtinValues,
        builtinTypes,
        imported,
        stdlibFns: kinds('fn'),
        stdlibTypes: kinds('struct', 'enum', 'trait', 'type', 'domain'),
        stdlibConsts: kinds('const', 'context'),
    };
}

/** Names the compiler's prelude knows that the tables leave out on purpose. */
const UNLISTED_BUILTINS: Record<string, string> = {
    INF: 'no INF sentinel; use ?Int / none',
    Opt: 'spelled ?T',
    argmax: 'checked, but cpl run has no lowering yet',
    argmin: 'checked, but cpl run has no lowering yet',
    columns: 'checked, but cpl run has no lowering yet',
    last: 'checked, but cpl run has no lowering yet',
    take: 'checked as a builtin, but cpl run has no lowering yet (std.seq.take needs a use)',
};

test('every table entry is a name edition 0.3 ships: no phantom symbols', () => {
    const real = shipped();
    const phantoms = (names: readonly string[], known: (name: string) => boolean) => names.filter(name => !known(name));
    const fromPrelude = (name: string) => real.imported.has(name);
    assert.deepEqual(phantoms(PRELUDE_TYPES, name => real.builtinTypes.has(name)), [], 'PRELUDE_TYPES not in prelude.rs');
    assert.deepEqual(phantoms(STDLIB_TYPES, name => real.stdlibTypes.includes(name)), [], 'STDLIB_TYPES not declared in std/');
    assert.deepEqual(
        phantoms(BUILTIN_VALUES, name => real.builtinValues.has(name)),
        [],
        'BUILTIN_VALUES not in prelude.rs',
    );
    assert.deepEqual(
        phantoms(PRELUDE_VALUES, name => real.builtinValues.has(name) || (fromPrelude(name) && real.stdlibFns.includes(name))),
        [],
        'PRELUDE_VALUES neither built in nor imported by std/prelude.cp',
    );
    assert.deepEqual(
        phantoms(STDLIB_VALUES, name => real.stdlibFns.includes(name) && !fromPrelude(name)),
        [],
        'STDLIB_VALUES not a stdlib fn that needs a `use`',
    );
    assert.deepEqual(
        phantoms(PRELUDE_CONSTANTS, name => real.stdlibConsts.includes(name) && fromPrelude(name)),
        [],
        'PRELUDE_CONSTANTS not a stdlib const imported by std/prelude.cp',
    );
    assert.deepEqual(
        phantoms(STDLIB_CONSTANTS, name => real.stdlibConsts.includes(name) && !fromPrelude(name)),
        [],
        'STDLIB_CONSTANTS not a stdlib const that needs a `use`',
    );
    for (const name of [...PRELUDE_TYPES, ...PRELUDE_VALUES]) {
        assert.ok(!(name in UNLISTED_BUILTINS), `${name} is listed, but ${UNLISTED_BUILTINS[name]}`);
    }
});

test('every name edition 0.3 ships is in a table: no missing symbols', () => {
    const real = shipped();
    const listed = new Set([...PRELUDE_TYPES, ...STDLIB_TYPES, ...PRELUDE_VALUES, ...STDLIB_VALUES, ...PRELUDE_CONSTANTS, ...STDLIB_CONSTANTS]);
    const builtins = [...real.builtinTypes, ...real.builtinValues].filter(name => !(name in UNLISTED_BUILTINS));
    assert.deepEqual(builtins.filter(name => !listed.has(name)), [], 'prelude.rs names missing from the tables');
    const stdlib = [...real.stdlibFns, ...real.stdlibTypes, ...real.stdlibConsts, ...real.imported];
    assert.deepEqual(stdlib.filter(name => !listed.has(name)), [], 'std/ names missing from the tables');
    for (const name of Object.keys(UNLISTED_BUILTINS)) {
        assert.ok(real.builtinValues.has(name) || real.builtinTypes.has(name), `UNLISTED_BUILTINS has ${name}, which prelude.rs no longer knows`);
    }
});

test('stale v1 and removed v2.1 names stay out of the tables; decorators match 0.2.2', () => {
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
