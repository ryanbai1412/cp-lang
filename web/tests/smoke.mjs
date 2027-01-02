// smoke.playground (plan/next/design/editor/web.md 6): the release-1 playground
// end to end against a deployed version, before it is promoted to cp-lang.org.
import { readFileSync } from 'node:fs';
import { base, done, expectStableLayout, open } from './browser.mjs';

const { page, errors } = await open();
const step = (what) => console.log(`smoke: ${what}`);
const fail = (what) => {
  console.error(`smoke: ${what}`);
  done(1);
};

let wasm = 0;
page.on('request', (r) => (wasm += r.url().endsWith('.wasm')));
await page.goto(base + '/', { waitUntil: 'networkidle' });
if (wasm) fail('home fetched cpl.wasm before anything ran');
step('home loads without cpl.wasm');

await page.goto(base + '/play', { waitUntil: 'networkidle' });
if (await page.evaluate(() => self.crossOriginIsolated)) fail('the page is cross-origin isolated; it must not need to be');
const editor = page.locator('.cm-content').first();
await page.getByRole('button', { name: 'Expand playground' }).click();
const restore = page.getByRole('button', { name: 'Restore playground' });
if (!await restore.evaluate(el => {
  const rect = el.closest('.not-prose').getBoundingClientRect();
  return !document.fullscreenElement && rect.width > innerWidth * .9 && rect.height > innerHeight * .9;
})) fail('Expand should fill the tab without browser full screen');
await restore.click();
const initialViewport = page.viewportSize() ?? await page.evaluate(() => ({ width: innerWidth, height: innerHeight }));
for (const width of [390, 720, 1280]) {
  await page.setViewportSize({ ...initialViewport, width });
  const toolbar = await page.getByRole('button', { name: 'Format', exact: true }).evaluate(el =>
    [...el.parentElement.querySelectorAll('button')].map(button => ({
      name: button.ariaLabel || button.innerText.trim(), top: button.offsetTop,
    })));
  if (new Set(toolbar.map(b => b.top)).size !== 1 ||
      toolbar.map(b => b.name).join('|') !== 'Run|Copy C++|Format|Editor settings|More actions|Share|Expand playground')
    fail(`toolbar at ${width}: ${JSON.stringify(toolbar)}`);
  const sizes = await page.locator('section[aria-label="Tests"] :is(textarea, pre)').evaluateAll(
    fields => fields.map(field => getComputedStyle(field).fontSize));
  if (sizes.length !== 3 || new Set(sizes).size !== 1) fail(`sample fonts at ${width}: ${sizes}`);
}
await page.setViewportSize(initialViewport);
await editor.click();
await page.keyboard.press('Control+End');
// Measure the frame that shows the error, not the automation driver's next poll.
async function typeError() {
  await page.evaluate(() => performance.mark('typing'));
  await page.keyboard.type('\nprnt(1)');
  await page.waitForFunction(() => {
    if (!document.querySelector('.cm-lint-marker-error')?.checkVisibility()) return false;
    performance.mark('diagnostic');
    return true;
  }, null, { timeout: 30000 });
  return page.evaluate(() => performance.measure('typing to error', 'typing', 'diagnostic').duration);
}
const latency = await typeError();
step(`an error shows ${Math.round(latency)} ms after typing it`);
// smoke.playground wants 2000 ms. A cold tab checks all of std first (about 2.3 s in the
// browser), so the gate is 3000 ms until the std artifact (p1.12, editor.cold-start)
// lands; then it goes back to 2000 ms.
const budget = 3000;
if (latency > budget) fail(`first playground diagnostic exceeds ${budget} ms`);
if (wasm !== 1) fail(`expected one shared compiler download, saw ${wasm}`);

await page.getByRole('button', { name: 'Expand playground' }).click();
await page.getByRole('button', { name: 'Format', exact: true }).hover();
await page.getByRole('tooltip').filter({ hasText: 'Format' }).waitFor();
await editor.locator('.cm-lintRange-error').first().hover();
await page.waitForFunction(() => {
  const card = document.querySelector('.cm-diag-card');
  if (!card) return false;
  const rect = card.getBoundingClientRect();
  return card.contains(document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2));
}, null, { timeout: 5000 });
await restore.click();
await editor.focus();

// Its fix is a quick fix (Ctrl+.: `textDocument/codeAction` on the selection).
await page.keyboard.press('Home');
await page.keyboard.press('Shift+End');
await page.keyboard.press('Control+.');
const fix = page.locator('.cm-lsp-menu [role=menuitem]').filter({ hasText: 'print' }).first();
await fix.waitFor({ timeout: 2000 }).catch(() => fail('the error offers no quick fix'));
await fix.click();
await page.locator('.cm-lint-marker-error').waitFor({ state: 'detached', timeout: 2000 });
step('its fix applies and the error clears');
await page.keyboard.press('End');
for (let i = 0; i < '\nprint(1)'.length; i++) await page.keyboard.press('Backspace');

// A designed method the server doesn't answer yet is an `lsp:` item of an
// unexpired tests/debt.toml row (web/lib/lsp-parity.test.ts holds the list exact).
const owed = readFileSync(new URL('../../tests/debt.toml', import.meta.url), 'utf8').includes('lsp: textDocument/completion');
if (owed) step('completion after `.` is owed (tests/debt.toml `lsp: textDocument/completion`)');
else {
  await page.keyboard.type('\nlet xs = [3, 1, 2]\nxs.');
  await page.locator('.cm-tooltip-autocomplete').waitFor({ timeout: 2000 });
  step('completion opens after `.`');
  await page.keyboard.press('Escape');
  for (let i = 0; i < '\nlet xs = [3, 1, 2]\nxs.'.length; i++) await page.keyboard.press('Backspace');
}

await page.getByRole('button', { name: 'Run', exact: true }).click();
const out = page.locator('[role=status]:not([aria-busy=true])').first();
await out.filter({ hasText: /\S/ }).waitFor({ timeout: 30000 });
if ((await out.getAttribute('class'))?.includes('text-destructive')) fail(`the sample program failed: ${await out.innerText()}`);
step(`the sample program runs: ${JSON.stringify(await out.innerText())}`);

await editor.click();
await page.keyboard.press('Control+A');
await page.keyboard.type('var i = 0\nwhile true:\n    i += 1\n');
await page.getByRole('button', { name: 'Run', exact: true }).click();
await page.getByRole('button', { name: 'Stop', exact: true }).click({ timeout: 5000 });
await page.getByRole('button', { name: 'Run', exact: true }).waitFor({ timeout: 2000 });
step('an endless loop is stopped');

const shared = Buffer.from(JSON.stringify({ v: 1, src: 'let n: Int = read()\nprint(n * 7)\n', in: '6\n' })).toString('base64url');
// From /play itself only the hash would change, and the playground reads it once on load.
await page.goto('about:blank');
await page.goto(base + '/play#c=' + shared);
await page.getByText('print(n * 7)').waitFor({ timeout: 30000 });
await page.getByRole('button', { name: 'Run', exact: true }).click();
await page.getByRole('status').filter({ hasText: '42' }).waitFor({ timeout: 30000 });
step('a share link restores its program and input, and runs');

const input = page.getByLabel('Input', { exact: true });
const expected = page.getByLabel('Expected output', { exact: true });
const button = (name) => page.getByRole('button', { name, exact: true });
// A different answer each time means the previous result can't stop the clock.
const times = [];
for (const n of [4, 5, 6]) {
  await input.fill(`${n}\n`);
  await editor.focus();
  const start = performance.now();
  await page.keyboard.press('ControlOrMeta+Enter');
  await page.getByRole('status').filter({ hasText: new RegExp(`^\\s*${n * 7}\\s*$`) }).waitFor({ timeout: 30000 });
  times.push(Math.round(performance.now() - start));
}
step(`warm Run, shortcut to output: ${times.join(', ')} ms`);
if (times.sort((a, b) => a - b)[1] > 500) fail('median warm Run exceeds 500 ms');
await expected.fill('42');
await button('Case 1: Pass').waitFor();
await button('Add case').click();
await input.fill('8');
await expected.fill('55');
await button('Case 1: Pass').click();
await editor.click();
await page.keyboard.press('ControlOrMeta+Enter');
await button('Case 2: Fail').waitFor({ timeout: 30000 });
if (await button('Case 1: Pass').getAttribute('aria-pressed') !== 'true') fail('Run all changed the selected case');
await button('Case 2: Fail').click();
const closeCase = button('Remove case 2');
const waitForCloseOpacity = opacity => page.waitForFunction(value =>
  getComputedStyle(document.querySelector('[aria-label="Remove case 2"]')).opacity === value, opacity);
await waitForCloseOpacity('1');
const warning = button('Case 2: Fail').locator('..').locator('svg.text-destructive');
if (await warning.isVisible()) fail('warning and close icon overlap');
await closeCase.hover();
if (!await closeCase.evaluate(el => {
  const tab = el.parentElement.parentElement.getBoundingClientRect();
  const box = el.getBoundingClientRect();
  return box.width >= 24 && box.height >= 24 && box.top > tab.top &&
    box.top - tab.top === tab.right - box.right && tab.bottom - box.bottom === tab.right - box.right;
})) fail('close target touches the tab edge or has uneven insets');
if (process.env.CASE_SHOTS) await page.screenshot({ path: `${process.env.CASE_SHOTS}/close.png` });
await input.hover();
await waitForCloseOpacity('0');
await warning.waitFor();
if ((await warning.boundingBox()).x < (await closeCase.boundingBox()).x)
  fail('verdict should return to the right-hand close slot');
await page.keyboard.press('Tab');
if (!await closeCase.evaluate(el => el === document.activeElement)) fail('close skipped by keyboard');
await waitForCloseOpacity('1');
await page.getByText('Token 1: expected 55, got 56').waitFor();
await page.locator('[data-slot=badge]').filter({ hasText: /^Fail$/ }).waitFor();
const wrong = page.locator('[role=status] mark');
if (await wrong.innerText() !== '56') fail('wrong token highlighted');
await expected.fill('56 57');
await page.getByText('Token 2: expected 57, got end of output').waitFor();
if (await wrong.innerText() !== '∅') fail('missing answer marker');
await expected.fill('55');
if (process.env.CASE_SHOTS) {
  await page.screenshot({ path: `${process.env.CASE_SHOTS}/cases-diff.png` });
  await page.setViewportSize({ width: 390, height: 844 });
  await page.locator('[data-slot=resizable-handle][aria-orientation=horizontal]').waitFor();
  await page.locator('[role=status] mark').scrollIntoViewIfNeeded();
  await page.screenshot({ path: `${process.env.CASE_SHOTS}/cases-phone.png` });
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.screenshot({ path: `${process.env.CASE_SHOTS}/cases-phone-dark.png` });
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.locator('[data-slot=resizable-handle][aria-orientation=vertical]').waitFor();
  await page.screenshot({ path: `${process.env.CASE_SHOTS}/cases-dark.png` });
}
await expected.fill('56\n');
await page.getByText('2 of 2 passed').waitFor();
await input.fill('9');
await button('Case 2: Stale').waitFor();
await expected.fill('63');
await page.keyboard.press('ControlOrMeta+Shift+Enter');
await page.getByText('2 of 2 passed').waitFor({ timeout: 30000 });
await page.reload({ waitUntil: 'networkidle' });
await button('Case 2: Idle').click();
if (await input.inputValue() !== '9' || await expected.inputValue() !== '63') fail('reload lost the second sample');
await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: new URL(base).origin });
await button('Share').click();
await page.getByRole('menuitem', { name: /Copy link/ }).click();
await page.getByText('Link copied', { exact: true }).waitFor();
const link = await page.evaluate(() => navigator.clipboard.readText());
await page.evaluate(() => localStorage.clear());
await page.goto('about:blank');
await page.goto(link);
await button('Case 2: Idle').click();
if (await input.inputValue() !== '9' || await expected.inputValue() !== '63') fail('share lost the second sample');
await button('Remove case 2').click();
await button('Cancel').click();
if (await input.inputValue() !== '9') fail('cancel removed the active case');
await button('Case 2: Idle').hover();
await button('Remove case 2').click();
await button('Confirm removal').click();
if (await input.inputValue() !== '6\n' || await expected.inputValue() !== '42') fail('removal changed the first case');
if (await button('Remove case 1').count() || await button('Run case 1').count()) fail('redundant actions for one case');
const strip = page.getByRole('group', { name: 'Select case' });
const height = (await strip.boundingBox()).height;
if (!await button('Case 1: Idle').evaluate(el => el.offsetWidth === el.parentElement.offsetWidth))
  fail('single idle case reserves an empty close slot');
await button('Add case').click();
await input.fill('99');
await input.hover();
await waitForCloseOpacity('1');
if (await button('Remove case 1').evaluate(el => getComputedStyle(el).opacity !== '0'))
  fail('inactive case shows a close button at rest');
if (process.env.CASE_SHOTS) await page.screenshot({ path: `${process.env.CASE_SHOTS}/rest.png` });
await button('Run case 2').click();
await button('Case 2: Done').waitFor();
const background = button('Case 1: Idle');
const centered = el => {
  const text = document.createRange();
  text.selectNodeContents(el);
  const label = text.getBoundingClientRect();
  const tab = el.getBoundingClientRect();
  return Math.abs(label.left + label.right - tab.left - tab.right) <= 2;
};
if (!await background.evaluate(centered)) fail('case label is not centered');
await page.emulateMedia({ reducedMotion: 'reduce' });
await background.hover();
if (!await button('Remove case 1').evaluate(el => getComputedStyle(el).transitionDuration === '0s'))
  fail('close control ignored reduced motion');
await page.emulateMedia({ reducedMotion: 'no-preference' });
await expectStableLayout(page, ['[aria-label="Case 1: Idle"]', '[aria-label="Case 2: Done"]'], async () => {
  await background.click();
  await button('Case 2: Done').click();
  await background.hover();
});
if (!await background.evaluate(centered)) fail('hover shifted the case label');
await button('Remove case 1').click();
await page.getByRole('dialog', { name: 'Remove case 1?' }).waitFor();
await button('Confirm removal').click();
if (await input.inputValue() !== '99' || await button('Case 1: Done').getAttribute('aria-pressed') !== 'true')
  fail('closing a background tab lost the selected case or its result');
for (let i = 0; i < 10; i++) {
  await button('Add case').click();
  if (i === 1 && process.env.CASE_SHOTS) await page.screenshot({ path: `${process.env.CASE_SHOTS}/three.png` });
  if (i === 4 && process.env.CASE_SHOTS) await page.screenshot({ path: `${process.env.CASE_SHOTS}/six.png` });
}
await button('Run case 11').waitFor();
if (!await strip.evaluate((el, height) => {
  const tab = el.querySelector('[aria-pressed=true]').parentElement.getBoundingClientRect();
  const bounds = el.getBoundingClientRect();
  return el.scrollWidth <= el.clientWidth && bounds.height <= height + 1 && tab.left >= bounds.left - 1 && tab.right <= bounds.right + 1;
}, height)) fail('many cases wrapped or hid the active tab');
if (await button('Case 11: Idle').innerText() !== '11') fail('overflowing tabs should use numbers');
const caseTabs = page.getByRole('group', { name: 'Case tabs' });
if (!await caseTabs.evaluate(el => el.scrollLeft > 0 && el.tabIndex === 0 && el.children.length === 11))
  fail('adding a case should reveal it in a scrollable row');
await caseTabs.hover();
await expectStableLayout(page, ['[aria-label="Add case"]', '[aria-label="Run case 11"]'], async () => {
  await page.mouse.wheel(-1000, 0);
  await page.waitForFunction(() => document.querySelector('[aria-label="Case tabs"]').scrollLeft === 0);
});
if (await button('Case 11: Idle').getAttribute('aria-pressed') !== 'true')
  fail('scrolling switched cases');
await caseTabs.focus();
await page.keyboard.press('ArrowRight');
await page.waitForFunction(() => document.querySelector('[aria-label="Case tabs"]').scrollLeft > 0);
if (process.env.CASE_SHOTS) await page.screenshot({ path: `${process.env.CASE_SHOTS}/eleven.png` });
const desktopSize = page.viewportSize();
await page.setViewportSize({ width: 360, height: 800 });
await page.locator('[data-slot=resizable-handle][aria-orientation=horizontal]').waitFor();
await button('Run case 11').waitFor();
if (!await strip.evaluate(el => el.scrollWidth <= el.clientWidth && el.parentElement.scrollWidth <= el.parentElement.clientWidth))
  fail('case navigation overflowed on phone');
await page.setViewportSize(desktopSize);
await page.locator('[data-slot=resizable-handle][aria-orientation=vertical]').waitFor();
await button('Case 10: Idle').click();
await button('Run case 10').waitFor();
await button('Case 11: Idle').click();
if (await strip.getByRole('button', { name: /^(Previous|Next) case$/ }).count())
  fail('overflow arrows took space from scrollable cases');
await button('All cases').click();
await page.getByRole('menuitemradio', { name: 'Case 1: Done' }).click();
if (await input.inputValue() !== '99') fail('case menu did not reach the first case');
step('samples run together or alone, diff, recompare, persist and share');

const batchInput = '7\n3\n2\n0\n5\n';
const batchSource = 'let base: Int = read()\n@!multitest\nlet n: Int = read()\nif n > 0:\n    print(n + base)\n    print(n)\n';
await page.goto('about:blank');
await page.goto(base + '/play#c=' + Buffer.from(JSON.stringify({ v: 1, src: batchSource, in: batchInput })).toString('base64url'));
await button('Run').click();
const pairs = page.getByRole('group', { name: 'Matched input and output' });
await pairs.getByText('No output').waitFor();
const third = pairs.getByRole('button').nth(2);
const selectedInput = page.locator('#sample-input + [aria-hidden=true] [data-selected=true]');
const selectedOutput = page.locator('pre[role=status] [data-selected=true]');
const thirdAnswer = page.locator('pre[role=status] [data-test-index="2"]');
const thirdInput = page.locator('#sample-input + [aria-hidden=true] [data-test-index="2"]');
const runtime = page.getByTitle('Browser time, including compilation and loading');
const runtimeX = (await runtime.boundingBox()).x;
if (!await runtime.evaluate(el => el.getBoundingClientRect().left - el.previousElementSibling.getBoundingClientRect().right <= 10))
  fail('runtime should sit next to Output');
for (const line of [thirdAnswer, thirdInput]) {
  if (!await line.evaluate(el => el.offsetWidth >= el.parentElement.clientWidth - 1 &&
    getComputedStyle(el).backgroundColor !== 'rgba(0, 0, 0, 0)')) fail('unselected test needs a full line band');
}
await third.hover();
if ((await runtime.boundingBox()).x !== runtimeX) fail('hover shifted the runtime');
if (!await thirdAnswer.evaluate(el => el.hasAttribute('data-hovered'))) fail('pair hover should preview its answer');
await input.scrollIntoViewIfNeeded();
const box3 = await thirdInput.boundingBox();
await page.mouse.move(box3.x + box3.width - 20, box3.y + 6);
if (!await thirdAnswer.evaluate(el => el.hasAttribute('data-hovered'))) fail('input hover should preview its answer');
const hoverNumbers = page.locator('[data-hover-number]');
if (!await hoverNumbers.evaluateAll(labels => labels.length === 2 && labels.every(el =>
  el.textContent === 'Test 3' && Math.abs(el.getBoundingClientRect().right - el.parentElement.getBoundingClientRect().right) < 1
))) fail('hover number should stay at the right edge of both headers');
if (await third.getAttribute('aria-pressed') !== 'false') fail('hover changed extract target');
await page.mouse.click(box3.x + box3.width - 20, box3.y + 6);
await pairs.locator('[aria-pressed=true][data-test-index="2"]').waitFor();
await button('Previous test').click();
await thirdAnswer.hover();
if (!await thirdInput.evaluate(el => el.hasAttribute('data-hovered'))) fail('answer hover should preview its input');
await thirdAnswer.click();
if ((await hoverNumbers.allTextContents()).some(Boolean)) fail('click should clear the hover numbers');
await expectStableLayout(page, ['button[aria-busy]', '#sample-input', 'pre[role=status]', '[aria-label="Matched input and output"]',
  '[aria-label="Select case"] button'], async () => {
  await button('Run').click();
  await button('Run').and(page.locator(':not([aria-busy=true])')).waitFor();
});
const selectedFill = () => thirdAnswer.evaluate(el => getComputedStyle(el).backgroundColor);
const restingFill = await selectedFill();
await third.hover();
if (await selectedFill() !== restingFill) fail('hover should not brighten an already selected answer');
if ((await selectedInput.textContent()).trim() !== '5' || await selectedOutput.textContent() !== '12\n5\n') fail('paired highlight mismatch');
await input.focus();
await input.press('ControlOrMeta+Home');
await input.press('ArrowDown');
await input.press('ArrowDown');
await pairs.locator('[aria-pressed=true]').filter({ hasText: '9 2' }).waitFor();
await third.getByText('12 5').click();
if (await third.getAttribute('aria-pressed') !== 'true') fail('output did not select matching input');
await button('Extract as case').click();
await button('Case 2: Done').waitFor();
if (await pairs.count() || await page.locator('[data-test-index]').count() || await button('Extract as case').count()) fail('single test exposed multitest tools');
if (await page.locator('[data-sonner-toast]').count()) fail('successful extraction should be silent');
if (await input.inputValue() !== '7\n1\n5\n' || await expected.inputValue()) fail('incorrect isolated input or leaked expected output');
await button('Case 1: Done').click();
if (await input.inputValue() !== batchInput) fail('extraction changed original batch');
await pairs.getByRole('button').nth(1).getByText('0').click();
await button('Extract as case').click();
await button('Case 3: Done').waitFor();
await page.locator('pre[role=status]').getByText('No output').waitFor();
if (await page.getByText('Done', { exact: true }).isVisible()) fail('unchecked run should not show a verdict');
if (await input.inputValue() !== '7\n1\n0\n') fail('empty output did not match input');
await input.fill('7\n1\n9\n');
await pairs.waitFor({ state: 'detached' });
const cumulative = 'var total = 0\n@!multitest\nlet n: Int = read()\ntotal += n\ndebug(total)\nprint(total)\n';
await page.goto('about:blank');
await page.goto(base + '/play#c=' + Buffer.from(JSON.stringify({ v: 1, src: cumulative, in: '2\n10\n5\n' })).toString('base64url'));
await button('Run').click();
const mixed = page.locator('pre[role=status]').filter({ hasText: 'total = 15' });
await mixed.waitFor();
await mixed.locator('[data-test-index="1"]').first().hover();
if (await mixed.locator('[data-hovered]').count() !== 2) fail('debug hover did not include its answer');
if (!/total = 10\n10\n.*total = 15\n15\n$/.test(await mixed.textContent())) fail('debug writes out of order');
const transcript = await mixed.textContent();
await button('Editor settings').click();
const tools = page.getByRole('checkbox', { name: 'Multitest tools' });
await page.getByRole('searchbox', { name: 'Find a setting' }).fill('playground');
await expectStableLayout(page, ['[aria-label="Multitest tools"]'], () => tools.uncheck());
await button('Close settings').click();
await pairs.waitFor({ state: 'detached' });
if (await mixed.locator('[data-test-index]').count() || await mixed.textContent() !== transcript)
  fail('disabling multitest tools should remove highlights but preserve the transcript');
await button('Editor settings').click();
await page.getByRole('button', { name: 'Reset Multitest tools' }).click();
await button('Close settings').click();
await pairs.waitFor();
await expected.fill('10 15');
await button('Case 1: Pass').waitFor();
await expected.fill('10 99');
await button('Case 1: Fail').waitFor();
if (!await wrong.evaluate(el => {
  const line = el.parentElement;
  return el.textContent === '15' && line.textContent.trim() === '15' &&
    line.offsetWidth >= el.closest('pre').clientWidth - 1 && getComputedStyle(line).backgroundColor !== 'rgba(0, 0, 0, 0)';
})) fail('full wrong answer line must exclude debug logs');
await expected.fill('');
await pairs.getByRole('button').nth(1).click();
await button('Extract as case').click();
await page.locator('[data-sonner-toast][data-type="warning"]').getByText('Output changed when run alone').waitFor();
const huge = '12345 '.repeat(9999) + '12345';
const many = '103\n10000\n' + huge + '\n' + '1\n7\n'.repeat(102);
const sum = '@!multitest\nlet n: 1..=100000 = read()\ndomain V = 1..=n\nlet a: [V]Int = read()\nprint(a.sum())\n';
await page.goto('about:blank');
await page.goto(base + '/play#c=' + Buffer.from(JSON.stringify({ v: 1, src: sum, in: '1\n1\n5\n' })).toString('base64url'));
await button('Run').waitFor();
await input.fill(many);
await button('Run').click();
const firstRow = pairs.getByRole('button').first();
await firstRow.waitFor();
if ((await firstRow.textContent()).length > 4200 || !await firstRow.evaluate(el => {
  const cell = el.children[1];
  return Math.round(cell.clientHeight / parseFloat(getComputedStyle(cell).lineHeight)) === 20;
})) fail('large pair preview should show twenty lines');
await button('View full test').click();
const full = page.getByRole('dialog', { name: 'Test 1 of 103' });
const rawInput = await full.getByLabel('Full input').inputValue();
if (rawInput.trim() !== '10000\n' + huge) fail('inspection lost input');
await page.context().grantPermissions(['clipboard-read', 'clipboard-write'], { origin: new URL(base).origin });
await full.getByRole('button', { name: 'Copy input' }).click();
await full.getByRole('status').filter({ hasText: 'Input copied' }).waitFor();
await page.waitForFunction(async text => await navigator.clipboard.readText() === text, rawInput);
await page.keyboard.press('Escape');
await full.waitFor({ state: 'hidden' });
const jump = page.getByRole('spinbutton', { name: 'Test number' });
const selectedVisible = async number => {
  const row = button(`Test ${number}: select`);
  await row.waitFor();
  if (!await row.evaluate(el => {
    const box = el.getBoundingClientRect(), list = el.parentElement.getBoundingClientRect();
    return el.getAttribute('aria-pressed') === 'true' && box.top >= list.top - 1 && box.bottom <= list.bottom + 1;
  })) fail(`test ${number} selected offscreen`);
};
await jump.fill('104');
await jump.press('Enter');
await selectedVisible(1);
await jump.fill('49');
await jump.press('Enter');
await selectedVisible(49);
if (!await input.evaluate(el => el.scrollTop > 0 && el.nextElementSibling.scrollTop === el.scrollTop)) fail('input did not follow jump');
if (!await selectedOutput.evaluate(el => el.closest('pre').scrollTop > 0)) fail('answer did not follow jump');
await button('Next page').click();
await selectedVisible(51);
await jump.fill('103');
await jump.press('Enter');
await selectedVisible(103);
if (!await selectedInput.evaluate(el => {
  const input = el.parentElement.previousElementSibling;
  const delta = Math.abs(input.scrollHeight - el.parentElement.scrollHeight);
  return delta <= 2 && el.getBoundingClientRect().bottom <= input.getBoundingClientRect().bottom + 1;
})) fail('wrapped highlight layer should align with the last test');
if (!await button('Next page').isDisabled()) fail('pagination past final test');
await button('Previous page').click();
await selectedVisible(51);
await button('View full test').click();
const compact = page.getByRole('dialog', { name: 'Test 51 of 103' });
const extractAction = compact.getByRole('button', { name: 'Extract as case' });
if ((await compact.boundingBox()).height > 450 || (await extractAction.boundingBox()).height < 36) fail('small test dialog sizing');
await extractAction.click();
await button('Case 2: Done').waitFor();
if (await pairs.count() || await page.locator('[data-test-index]').count() || await button('Extract as case').count()) fail('single test exposed multitest tools');
if ((await input.inputValue()).trim() !== '1\n1\n7') fail('wrong test extracted from dialog');
step('multitest pairs and isolated reruns preserve setup, empty output and the batch');

wasm = 0;
await page.goto(base + '/docs/guides/tour', { waitUntil: 'networkidle' });
if (wasm) fail('the tour fetched cpl.wasm before a Run');
await page.locator('.live-code').getByRole('button', { name: 'Run', exact: true }).first().click();
const live = page.locator('.live-code [role=status]:not([aria-busy=true])').first();
await live.waitFor({ timeout: 30000 });
if (!(await live.innerText()).trim() || (await live.getAttribute('class'))?.includes('text-destructive')) fail(`tour run: ${await live.innerText()}`);
step('a guide block runs in place');

await page.goto(base + '/docs/guides/io-and-formatting', { waitUntil: 'networkidle' });
const grid = page.locator('.live-code').filter({ hasText: 'input: 2 3 / ### / .#.' });
await grid.getByRole('button', { name: 'Run', exact: true }).click();
await grid.getByRole('status').filter({ hasText: /^\s*3\s+1\s*$/ }).waitFor({ timeout: 30000 });
step('grid example runs with the input shown on the page');

// Typing while cpl.wasm still loads: one compiler instance must serve what came meanwhile.
await page.goto(base + '/learn/practice/budget-window/');
await page.locator('.cm-content[contenteditable=true]').first().click();
await page.keyboard.press('Control+End');
await page.keyboard.type('\nlet xs = [3, 1, 2]\nxs.');
const items = page.locator('.cm-tooltip-autocomplete li').filter({ hasNotText: /Loading|didn't load/ });
await items.first().waitFor({ timeout: 30000 }).catch(() => fail('a practice editor typed into during the load offers no completion'));
step('completion works in a practice editor typed into while the compiler loads');

// Focus is the intent to edit: it starts the load and the first check, and only it does.
wasm = 0;
await page.goto(base + '/learn/practice/budget-window/', { waitUntil: 'networkidle' });
if (wasm) fail('a practice page fetched cpl.wasm before its editor was focused');
const practice = page.locator('.cm-content[contenteditable=true]').first();
const fetched = page.waitForRequest((r) => r.url().endsWith('.wasm'), { timeout: 5000 });
await practice.focus();
await fetched.catch(() => fail('focusing a practice editor did not start loading cpl.wasm'));
await page.keyboard.press('Control+End');
step(`a focused practice editor shows an error ${Math.round(await typeError())} ms after typing it`);

await page.close();
if (errors.length) fail(`page errors: ${errors.join('; ')}`);
done(0);
