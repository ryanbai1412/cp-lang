// Stands in for the site's /wasm/cpl.js in unit tests: cpl.ts imports
// `${location.origin}/wasm/cpl.js`, and a test points location here and sets
// globalThis.spawnFakeLanguage and globalThis.fakeRun to what it gets.
export const spawnLanguage = () => globalThis.spawnFakeLanguage();
export const warm = () => globalThis.fakeWarm?.();
export const run = (...args) => globalThis.fakeRun(...args);
