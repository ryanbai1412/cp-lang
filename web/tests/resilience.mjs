// handbook/guidelines/site-checklist.md site/R17: when a service the site
// calls fails, the page degrades and says so instead of breaking.
import { base, done, open } from './browser.mjs';

const { page, errors } = await open();
const run = page.getByRole('button', { name: 'Run', exact: true });
const fail = (m) => {
  console.error(`resilience: ${m}`);
  done(1);
};
await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: new URL(base).origin });

// The share API is down: the full link, which needs no service, is copied instead.
await page.route('**/api/share', (r) => r.fulfill({ status: 503, contentType: 'application/json', body: '{"error":"down"}' }));
await page.goto(base + '/play');
await page.route('**/api/share', r => r.fulfill({ status: 201, json: { url: '/p/abcdefghij' } }), { times: 1 });
await page.getByRole('button', { name: 'Share' }).click();
await page.getByRole('menuitem', { name: /Copy short link.*Uploads code and tests/ }).click();
await page.locator('[data-sonner-toast][data-type="success"]').getByText('Short link copied').waitFor();
if (await page.evaluate(() => navigator.clipboard.readText()) !== `${base}/p/abcdefghij`) fail('wrong short link');
await page.getByRole('button', { name: 'Share' }).click();
await page.getByRole('menuitem', { name: /short link/ }).click();
await page.locator('[data-sonner-toast][data-type="warning"]').filter({ hasText: 'Short link unavailable' })
  .getByText('Copied the full link instead.').waitFor({ timeout: 10000 }).catch(() => fail('missing fallback warning'));
const copied = await page.evaluate(() => navigator.clipboard.readText());
if (!copied.includes('/play#c=')) fail(`a failed short link copied ${JSON.stringify(copied)}`);
console.log('share API down: the full link is copied');
const copyCpp = page.getByRole('button', { name: 'Copy C++', exact: true });
const cpp = page.getByRole('textbox', { name: 'Generated C++' });
const before = await page.locator('.cm-editor').first().boundingBox();
await copyCpp.click();
await page.locator('[data-sonner-toast]').filter({ hasText: 'C++ copied' }).getByRole('button', { name: 'View code' }).click();
const generated = await page.evaluate(() => navigator.clipboard.readText());
if (!generated.includes('main(') || await cpp.inputValue() !== generated) fail('preview differs from copied C++');
await page.keyboard.press('Escape');
await cpp.waitFor({ state: 'hidden' });
if ((await page.locator('.cm-editor').first().boundingBox()).y !== before.y) fail('Copy C++ shifted editor');
await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', { value: undefined }));
await page.getByRole('button', { name: 'Share' }).click();
await page.getByRole('menuitem', { name: /Copy link/ }).click();
if (await page.getByLabel('Share link').inputValue() !== copied) fail('manual copy lost the share link');
if (!await untilSelected()) fail('manual link was not selected');
async function untilSelected() {
  return page.waitForFunction(() => {
    const el = document.activeElement;
    return el?.getAttribute('aria-label') === 'Share link' && el.selectionStart === 0 && el.selectionEnd === el.value.length;
  }, null, { timeout: 3000 }).catch(() => false);
}
await page.keyboard.press('Escape');
await copyCpp.click();
await page.getByText(/Clipboard unavailable. Copy the selected code/).waitFor();
if (!await cpp.evaluate(el => el.value.includes('main(') && el.selectionStart === 0 && el.selectionEnd === el.value.length))
  fail('clipboard fallback did not select the C++');
console.log('clipboard unavailable: generated C++ is visible for manual copy');

// A short link's API is down: the playground says so and still runs. The
// worker serves /p/<id> as the playground page; the static server here doesn't.
const share = Promise.withResolvers();
await page.route('**/api/p/*', async (r) => {
  await share.promise;
  await r.abort();
});
await page.route(base + '/p/abcdefghij', r => r.continue({ url: base + '/play/' }));
await page.goto(base + '/p/abcdefghij');
const loading = page.getByRole('status').filter({ hasText: 'Loading editor' });
await loading.waitFor({ timeout: 2000 });
if (await page.getByRole('button', { name: 'Load an example' }).isEnabled())
  fail('a pending share could overwrite a newly selected example');
if (process.env.LOAD_SHOTS) {
  for (const width of [1280, 390]) {
    await page.setViewportSize({ width, height: 844 });
    for (const colorScheme of ['light', 'dark']) {
      await page.emulateMedia({ colorScheme });
      await page.screenshot({ path: `${process.env.LOAD_SHOTS}/loading-${width}-${colorScheme}.png` });
    }
  }
}
share.resolve();
await loading.waitFor({ state: 'detached' });
if (await page.getByRole('button', { name: 'Load an example' }).isDisabled())
  fail('examples stay disabled after a failed share');
await page.getByText('This share link could not be loaded.').waitFor({ timeout: 10000 }).catch(() => fail('an unreadable short link shows no notice'));
await run.click();
await page.getByRole('status').filter({ hasText: '115' }).waitFor({ timeout: 30000 }).catch(() => fail('the playground does not run after an unreadable short link'));
console.log('short link unreadable: the playground says so and runs');

// Hold the actual fetch: clicking Run must not claim execution before the worker starts.
const gate = Promise.withResolvers();
await page.route('**/*.wasm', async r => { await gate.promise; await r.continue(); });
await page.goto(base + '/play');
await run.click();
const waiting = page.getByText('Loading compiler (WASM)…', { exact: true });
await waiting.waitFor({ timeout: 8000 });
await page.getByRole('button', { name: 'Stop', exact: true }).click();
await waiting.waitFor({ state: 'detached' });
await run.click();
// Target discovery runs in the background. A queued inspection must not
// leave this retry waiting behind it for the entire worker deadline.
await waiting.waitFor({ timeout: 8000 });
gate.resolve();
await page.getByRole('status').filter({ hasText: '115' }).waitFor({ timeout: 30000 });
await waiting.waitFor({ state: 'detached' });
await page.unroute('**/*.wasm');
console.log('slow WASM: Run shows the load, Stop clears it, retry finishes');

// cpl.wasm can't be fetched: Run says why, and runs once it can.
await page.route('**/*.wasm', (r) => r.abort());
await page.goto(base + '/play');
await run.click();
const status = page.getByRole('status').last();
await status.filter({ hasText: "can't load the compiler" }).waitFor({ timeout: 8000 })
  .catch(() => fail('Run with no cpl.wasm does not say the compiler failed to load'));
console.log(`wasm down: Run shows ${JSON.stringify(await status.innerText())}`);
await page.unroute('**/*.wasm');
await run.click();
await status.filter({ hasText: '115' }).waitFor({ timeout: 30000 }).catch(() => fail('Run does not recover once cpl.wasm loads'));
console.log('wasm down: Run says so, and the next Run after it loads works');

// The compiler bundles std. Imports must work without a second service.
let requested = false;
await page.route('**/wasm/std/*.cp', (r) => { requested = true; return r.abort(); });
await page.goto(base + '/play');
await page.locator('.cm-content').first().click();
await page.keyboard.press('Control+A');
await page.keyboard.insertText('use std.sparse.{SparseTable}\nprint(SparseTable(min, [3, 1, 4]).fold(0..3))\n');
await run.click();
await page.getByRole('status').filter({ hasText: /^\s*1\s*$/ }).waitFor({ timeout: 30000 })
  .catch(() => fail('Run cannot import the bundled std module'));
if (requested) fail('Run still depends on separate std files');
console.log('std: Run imports from the bundled library');

if (errors.length) fail(`page errors: ${errors.join('; ')}`);
done(0);
