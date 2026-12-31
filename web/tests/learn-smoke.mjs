import { readFileSync } from 'node:fs';
import { buffer } from 'node:stream/consumers';
import assert from 'node:assert/strict';
import { base, done, open } from './browser.mjs';

const { page, errors } = await open();

await page.goto(base + '/learn/read/optionals');
await page.getByRole('button', { name: 'Run' }).first().click();
await page.getByRole('status').filter({ hasText: /^\s*4\s*$/ }).first().waitFor({ timeout: 30000 });
console.log('chapter example runs');

for (const id of ['halving-game', 'leaderboard', 'late-bus', 'scoreboard', 'echo-prefix']) {
  await page.goto(`${base}/learn/practice/${id}`);
  await page.evaluate((k) => localStorage.removeItem(k), `cp-solved:${id}`);
  await page.reload();
  const submit = page.getByRole('button', { name: 'Submit' });
  await submit.click();
  await page.getByText(/Wrong answer on test|Compile or runtime error/).waitFor({ timeout: 30000 });
  assert.equal(await page.evaluate((id) => localStorage.getItem(`cp-solved:${id}`), id), null);
  await page.locator('.cm-content').first().click();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.insertText(readFileSync(new URL(`../content/practice/${id}/ref.cp`, import.meta.url), 'utf8'));
  await page.getByText(/Wrong answer on test|Compile or runtime error/).waitFor({ state: 'hidden' });
  await submit.click();
  await page.getByText('All tests pass').waitFor({ timeout: 30000 });
  await page.getByText('Accepted', { exact: true }).waitFor();
  await page.getByTitle('Reset', { exact: true }).click();
  await page.getByText('Solved previously').waitFor();
  assert.equal(await page.getByText('All tests pass').count(), 0);
  console.log(`${id}: starter rejected, reference accepted`);
}
await page.goto(`${base}/learn/`);
const progress = page.getByRole('region', { name: 'Practice progress' });
await progress.getByText(/^5 of \d+ problems solved/).waitFor();
const resume = progress.getByRole('link', { name: 'Continue: Odd one out' });
assert.match(await resume.getAttribute('href'), /\/practice\/odd-one-out\/?$/);
const download = page.waitForEvent('download');
await progress.getByRole('link', { name: 'Export', exact: true }).click();
const backup = await buffer(await (await download).createReadStream());
assert.deepEqual(JSON.parse(backup.toString()).solved.sort(), ['echo-prefix', 'halving-game', 'late-bus', 'leaderboard', 'scoreboard']);
await page.evaluate(() => {
  localStorage.clear();
  localStorage.setItem('cp-solved:second-place', '1');
});
await page.reload();
await progress.getByText(/^1 of \d+ problems solved/).waitFor();
const upload = (buffer) => progress.locator('input[type=file]').setInputFiles({ name: 'progress.json', mimeType: 'application/json', buffer });
await upload(Buffer.from('{"version":1,"solved":["odd-one-out","invalid"]}'));
await progress.getByText(/Nothing changed/).waitFor();
await upload(backup);
await progress.getByText(/^6 of \d+ problems solved/).waitFor();
if (process.env.LEARN_SHOTS) await page.screenshot({ path: `${process.env.LEARN_SHOTS}/learn.png` });
const tab = await page.context().newPage();
await tab.goto(`${base}/learn/read/optionals/`);
await tab.getByText('Practice · 2 of 2 solved').waitFor();
await tab.getByText('Solved previously').waitFor();
await tab.evaluate(() => localStorage.setItem('cp-solved:odd-one-out', '1'));
await progress.getByText(/^7 of \d+ problems solved/).waitFor();
await tab.close();
await page.setViewportSize({ width: 390, height: 844 });
await page.emulateMedia({ colorScheme: 'dark' });
await page.goto(`${base}/learn/practice/`);
await progress.getByText('Continue: Collatz length').waitFor();
assert.ok(await page.locator('article table').evaluate((table) =>
  table.parentElement.scrollWidth <= table.parentElement.clientWidth));
if (process.env.LEARN_SHOTS) await page.screenshot({ path: `${process.env.LEARN_SHOTS}/practice-phone.png` });
await page.goto(`${base}/`);
assert.match(await page.getByRole('link', { name: 'Continue learning' }).getAttribute('href'), /\/practice\/collatz-length\/?$/);
await page.route('**/*.wasm', (route) => route.abort());
await page.goto(`${base}/learn/practice/odd-one-out/`);
await page.getByRole('button', { name: 'Submit' }).click();
await page.getByRole('alert').filter({ hasText: /load the compiler/ }).waitFor();
await page.unroute('**/*.wasm');
await page.getByRole('button', { name: 'Submit' }).click();
await page.getByText(/Wrong answer on test|Compile or runtime error/).waitFor();
await page.addInitScript(() => {
  Storage.prototype.getItem = () => { throw new Error('blocked'); };
  Storage.prototype.setItem = () => { throw new Error('blocked'); };
});
await page.goto(`${base}/learn/practice/late-bus/`);
await page.locator('.cm-content').first().click();
await page.keyboard.press('ControlOrMeta+a');
await page.keyboard.insertText(readFileSync(new URL('../content/practice/late-bus/ref.cp', import.meta.url), 'utf8'));
await page.getByRole('button', { name: 'Submit' }).click();
await page.getByText(/This solve will be lost/).waitFor();
await page.close();
console.log('page errors:', errors);
done(errors.length ? 1 : 0);
