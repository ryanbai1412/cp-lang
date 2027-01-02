// What each prebuild stage (web/scripts/<name>.mjs) reads and writes, as
// repo-relative paths (prebuild/cache.mjs has the syntax). A stage runs after
// every stage whose outputs it reads, so the order follows from these lists. prebuild.mjs skips
// a stage when these are unchanged and fails one that reads a repo file not
// listed here. `always` stages depend on something outside the repo (git
// HEAD, the network) and always run. `cpl` stages run the release `cpl`
// prebuild.mjs builds once and passes as $CPL.
// crates' build scripts read spec/ (the lint tables, for one), so it is a compiler input.
const compiler = ['crates', 'std', 'spec', 'Cargo.toml', 'Cargo.lock', '.cargo', 'rust-toolchain.toml'];

export const stages = [
  { name: 'wasm', inputs: [...compiler, 'scripts/build-wasm.sh'], outputs: ['dist/wasm', 'web/public/wasm'], env: ['CPL_CHANNEL', 'CPL_COMMIT'] },
  { name: 'wasm-size', always: true, inputs: ['dist/wasm', '.wasm-size', 'scripts/build-wasm.sh', 'web/scripts/wasm-crate-budgets.json', 'handbook/domains', 'tests/debt.toml'], outputs: [], env: ['WASM_SIZE_HISTORY', 'WASM_NAMES', 'GITHUB_ACTIONS', 'GITHUB_STEP_SUMMARY'] },
  { name: 'stamp', always: true, inputs: [], outputs: ['web/public/version.json'] },
  { name: 'releases', inputs: ['CHANGELOG.md'], outputs: ['web/content/docs/releases.mdx'] },
  { name: 'practice', inputs: ['web/content/practice', 'web/content/learn/read', 'web/content/learn/practice', '!web/content/learn/practice/index.mdx', '!web/content/learn/practice/meta.json'], outputs: ['web/content/learn/practice/index.mdx', 'web/content/learn/practice/meta.json', 'web/lib/course.json'] },
  { name: 'downloads', always: true, inputs: [], outputs: ['web/generated/downloads.json'] },
  { name: 'gen-ref', cpl: true, inputs: [...compiler, 'spec', 'web/content/learn/language', 'web/content/docs/guides/recipes.mdx', 'web/doc-examples-failing.tsv', 'web/doc-layout-gaps.tsv'], outputs: ['web/content/docs/ref', 'web/public/std-docs', 'web/generated/search-entries.json'], env: ['GEN_REF_WRITE'] },
  { name: 'gen-tools', cpl: true, inputs: compiler, env: ['CPL_CHANNEL', 'CPL_COMMIT'], outputs: ['web/content/generated/cli.json'] },
  { name: 'facts', inputs: ['Cargo.toml', 'CHANGELOG.md', 'spec', 'web/content', 'web/app', 'web/components', 'web/lib', '!web/lib/facts.json'], outputs: ['web/lib/facts.json'] },
  // gen-ref checks its own Markdown examples. The gate reads .mdx and .cp,
  // so its result can be reused after adding generated Markdown and indexes.
  { name: 'gate', cpl: true, inputs: [...compiler, 'web/content', '!web/content/docs/ref/**/*.md', '!web/content/docs/ref/**/*meta.json', 'examples', 'corpus/problems', 'scripts/corpus.py', 'scripts/build-wasm.sh', 'dist/wasm', 'web/public/wasm', 'tests/debt.toml', 'web/fences-failing.tsv'], outputs: ['web/.gate'], env: ['GATE_WRITE'] },
];

// The playground consumes the same CLI metadata and browser build as the site.
// Keep its partial gate outside .gate so it can never satisfy a publishing build.
export const playStages = [
  ...stages.filter(({ name }) => ['gen-tools', 'gen-ref', 'stamp', 'wasm'].includes(name))
    .map((stage) => {
      if (!stage.cpl) return stage;
      const inputs = [...stage.inputs, '!crates/cpl-wasm/js'];
      const args = stage.name === 'gen-ref' ? ['--preview'] : [];
      return { ...stage, inputs, args };
    }),
  {
    name: 'gate',
    args: ['--landing'],
    cpl: true,
    inputs: [...compiler, '!crates/cpl-wasm/js', 'web/content/landing', 'tests/debt.toml'],
    outputs: ['web/generated/play-status.json'],
  },
];

export const playInputs = new Set(playStages.flatMap((stage) => stage.inputs.filter((path) => !path.startsWith('!'))));

// Stages that run after every other stage, one at a time (a stage that times
// itself, which another chain's load on the runner would break).
export const alone = [];
