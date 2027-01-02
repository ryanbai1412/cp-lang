import { readFileSync } from 'node:fs';
import { buffer } from 'node:stream/consumers';
import assert from 'node:assert/strict';
import { base, done, expectStableLayout, open } from './browser.mjs';

const { page, errors } = await open();

await page.goto(base + '/learn/read/optionals');
await page.getByRole('button', { name: 'Run' }).first().click();
await page.getByRole('status').filter({ hasText: /^\s*4\s*$/ }).first().waitFor({ timeout: 30000 });
console.log('chapter example runs');

await page.goto(base + '/play');
await page.getByRole('button', { name: 'Load an example' }).click();
await page.getByRole('menuitem', { name: 'Stress test: fast vs brute' }).click();
const starter = readFileSync(new URL('../content/landing/play/stress.cp', import.meta.url), 'utf8');
const editor = page.locator('.cm-content').first();
await editor.getByText('fn fast', { exact: false }).first().waitFor();
await page.getByRole('button', { name: 'Run', exact: true }).click();
await page.getByRole('status').filter({ hasText: /^\s*OK\s*$/ }).waitFor({ timeout: 30000 });
await editor.click();
await page.keyboard.press('ControlOrMeta+a');
await page.keyboard.insertText(starter.replace('(n + 1)', '(n - 1)'));
await page.getByRole('button', { name: 'Run', exact: true }).click();
await page.getByRole('status').filter({ hasText: /^\s*1 6 15 21\s*$/ }).waitFor({ timeout: 30000 });
console.log('Playground stress example runs and catches the documented mismatch');

// A real generator makes a variable-length row. Shrinking must regenerate
// the row, keep the failing input and leave the submission independently editable.
const button = name => page.getByRole('button', { name, exact: true });
const replace = async (target, text) => {
  await target.focus();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.insertText(text);
};
const reads = 'let n: Int = read()\nlet a: [n]Int = read()\n';
const alternatives = `
@alt(program)
fn brute():
    let n: Int = read()
    let a: [n]Int = read()
    print(n)

@gen fn rows():
    let n = gen(1..=8)
    print(n)
    print([n] i => 1)
`;
const broken = reads + 'print(n + 1)\n' + alternatives;
const fixed = reads + 'print(a.len)\n' + alternatives;
await replace(editor, broken);
await button('Stress').click();
const stress = page.getByRole('region', { name: 'Stress' });
await button('Preview input').click();
const generated = stress.getByLabel('Generated input');
const original = '5\n1 1 1 1 1\n';
assert.equal(await generated.textContent(), original);
await button('Next input').click();
await stress.getByText('Preview 2').waitFor();
assert.equal(await generated.textContent(), '3\n1 1 1\n');
await button('Start stress').click();
await button('Show original').waitFor({ timeout: 20000 });
await stress.getByText('Search finished').waitFor();
assert.equal(await generated.textContent(), '1\n1\n');
await stress.getByText('Outputs differ · token 1').waitFor();
if (process.env.LEARN_SHOTS) await page.screenshot({ path: `${process.env.LEARN_SHOTS}/stress.png` });
await button('Show original').click();
assert.equal(await generated.textContent(), original);
await replace(editor, broken.replace('gen(1..=8)', 'badName'));
await button('Preview input').click();
await stress.getByRole('alert').filter({ hasText: 'Generator' }).waitFor();
assert.equal(await generated.textContent(), original);
await replace(editor, broken.replace('    print(n)\n\n@gen', '    print(n + 2)\n\n@gen'));
await button('Show smaller').click();
assert(await button('Add as test').isDisabled());
await button('Replay').click();
await stress.getByText('Replay on current code').waitFor();
assert(await button('Add as test').isEnabled());
await button('Show original').click();
assert(await button('Add as test').isDisabled());
await replace(editor, broken);
await button('Show smaller').click();
await button('Replay').click();
await stress.getByText('Replay on current code').waitFor();
assert(await button('Add as test').isEnabled());

// Debug takes the displayed bytes. An invalid edit must leave the recording
// available, and retry must keep using those bytes, even with case 1 selected.
const debug = page.getByRole('region', { name: 'Debugger' });
const output = debug.getByLabel('Recorded output');
await button('Debug input').click();
await debug.getByRole('button', { name: /Stress input ·/ }).click();
assert.equal(await debug.getByLabel('Recorded input').textContent(), '1\n1\n');
assert.equal(await output.textContent(), '2\n');
const position = debug.getByRole('slider', { name: 'Event' });
await position.press('Home');
const selected = await position.inputValue();
await button('Stress').click();
await button('Debug').click();
await button('Re-record Stress input').waitFor();
assert.equal(await position.inputValue(), selected);
assert.equal(await debug.getByLabel('Recorded input').textContent(), '1\n1\n');
await replace(editor, 'let bad =');
await button('Re-record Stress input').click();
await debug.getByRole('alert').waitFor();
const explanation = debug.getByRole('alert').getByRole('link').first();
const href = await explanation.getAttribute('href');
assert.match(href, /^\/errors\/E\d{4}$/);
assert.equal(await output.textContent(), '2\n');
await replace(editor, fixed);
await button('Re-record Stress input').click();
await debug.getByText('Earlier code').waitFor({ state: 'hidden' });
assert.equal(await output.textContent(), '1\n');
await position.press('Home');
await button('Tests').click();
await button('Debug').click();
await button('Record case 1').waitFor();
assert.equal(await position.inputValue(), selected);
assert.equal(await debug.getByLabel('Recorded output').textContent(), '1\n');
await button('Stress').click();
assert.equal(await generated.textContent(), '1\n1\n');
await button('Replay').click();
await stress.getByText('Outputs agree').waitFor();
await button('Add as test').click();
assert.equal(await page.getByLabel('Input', { exact: true }).inputValue(), '1\n1\n');
assert.equal(await page.getByLabel('Expected output', { exact: true }).inputValue(), '1\n');
await button('Run case 2').click();
await button('Case 2: Pass').waitFor();
const desktop = page.viewportSize();
await page.setViewportSize({ width: 375, height: 740 });
await button('Stress').click();
await button('Check fix & continue').click();
await stress.getByText('Rechecked input agrees').waitFor();
await button('Stop').click();
await button('Start stress').waitFor();
await stress.getByText('Stopped', { exact: false }).waitFor();
assert(await stress.evaluate(el => el.scrollWidth <= el.clientWidth));
await page.setViewportSize(desktop);
console.log('Stress shrinks a valid row, replays the fix and promotes it to Tests');

// A recording follows the selected case, independent of the expected output.
await button('Tests').click();
const input = page.getByLabel('Input', { exact: true });
await input.fill('2');
await page.getByLabel('Expected output', { exact: true }).fill('');
const bump = `var total = 0
fn add(x: Int) -> Int:
    x + 1
fn bump(k: Int):
    total = total + add(k)
let n: Int = read()
for i in 0..n:
    bump(i)
print(total)
`;
await replace(editor, bump);
// The fold marker should appear as soon as the server returns ranges,
// without scrolling or editing again. Debug must reveal a hidden write.
const fold = page.locator('.cm-foldGutter').first().getByTitle('Fold line', { exact: true });
await fold.nth(2).waitFor({ timeout: 8000 });
assert.ok(await fold.first().evaluate(marker => {
  const center = el => el.getBoundingClientRect().left + el.getBoundingClientRect().width / 2;
  return Math.abs(center(marker.querySelector('path')) - center(marker)) < 1;
}), 'fold chevron is centered');
await page.keyboard.insertText('\n');
assert.equal(await fold.count(), 3, 'typing below the loop keeps the fold controls in place');
await fold.first().click();
await fold.first().click();
assert.equal(await editor.locator('.cm-foldPlaceholder').count(), 2);
assert.doesNotMatch(await editor.innerText(), /total = total/);
await button('Debug').click();
await output.filter({ hasText: /^3\s*$/ }).waitFor();
const history = debug.getByRole('combobox', { name: 'History' });
await history.click();
await page.getByRole('option', { name: 'total (3)', exact: true }).click();
const event = debug.getByRole('status').filter({ hasText: 'total =' });
await event.getByText('total = 1 → 3').waitFor();
assert.match(await event.innerText(), /bump\(1\)/);
await editor.locator('.cm-recordedLine').filter({ hasText: 'total = total + add(k)' }).waitFor();
await editor.locator('.cm-line').filter({ hasText: 'fn add' }).locator('.cm-foldPlaceholder').waitFor();
await editor.focus();
assert.ok(await editor.locator('.cm-line').last().evaluate(line => line.contains(getSelection().anchorNode)),
  'following a write leaves the caret at the end of the program');
if (process.env.LEARN_SHOTS) await page.screenshot({ path: `${process.env.LEARN_SHOTS}/debug.png` });
await button('Previous event').click();
await event.getByText('total = 0 → 1').waitFor();
assert.match(await event.innerText(), /bump\(0\)/);
await button('Tests').click();
await editor.locator('.cm-recordedLine').waitFor({ state: 'detached' });
await button('Debug').click();
await event.getByText('total = 0 → 1').waitFor();
await editor.locator('.cm-recordedLine').filter({ hasText: 'total = total + add(k)' }).waitFor();
await debug.getByRole('slider').press('ArrowRight');
await event.getByText('total = 1 → 3').waitFor();
await button('Line 5 history').click();
await event.getByText('total = 1 → 3').waitFor();
await button('Entry').click();
await debug.getByRole('status').getByText('bump(1)', { exact: true }).waitFor();
await button('Return').click();
await debug.getByRole('status').getByText(/^bump returned/).waitFor();
await replace(editor, bump.replace('x + 1', 'x + 2'));
await debug.getByText('Earlier code').waitFor();
assert.equal(await editor.locator('.cm-recordedLine').count(), 0);
await button('Re-record case 2').click();
await debug.getByText('Earlier code').waitFor({ state: 'hidden' });
await history.click();
await page.getByRole('option', { name: 'total (3)', exact: true }).click();
await event.getByText('total = 2 → 5').waitFor();
await button('Tests').click();
assert.equal(await input.inputValue(), '2');
await input.fill('0');
await replace(editor, 'let n: Int = read()\nprint(10 / n)\n');
await button('Debug').click();
await debug.getByText(/division by zero/).waitFor();
const why = debug.getByRole('link', { name: /Explain R0203/ });
assert.equal(await why.getAttribute('href'), '/errors/R0203');
assert.equal(await why.getAttribute('target'), '_blank');
const [explain] = await Promise.all([page.waitForEvent('popup'), why.click()]);
await explain.getByRole('heading', { name: 'R0203', exact: true }).waitFor();
await explain.close();
assert.equal(await debug.getByRole('slider').count(), 0, 'one event needs no slider');
await editor.locator('.cm-recordedLine').filter({ hasText: 'print(10 / n)' }).waitFor();
await debug.getByRole('button', { name: /n = 0/ }).click();
await button('Jump to trap').click();
await editor.locator('.cm-recordedLine').filter({ hasText: 'print(10 / n)' }).waitFor();
await page.setViewportSize({ width: 375, height: 740 });
const shareBox = await button('Share').boundingBox();
const runBox = await button('Run all').boundingBox();
assert.ok(shareBox.y < runBox.y + runBox.height && shareBox.x + shareBox.width <= 375,
  'Share fits beside Run all without wrapping or clipping');
if (process.env.LEARN_SHOTS) await page.screenshot({ path: `${process.env.LEARN_SHOTS}/trap.png` });
assert(await debug.evaluate(el => el.scrollWidth <= el.clientWidth));
await button('Tests').click();
await editor.locator('.cm-recordedLine').waitFor({ state: 'detached' });
await button('Debug').click();
await debug.getByText(/division by zero/).waitFor();
assert.equal(await output.textContent(), 'Empty');
assert.equal((await debug.innerText()).match(/division by zero/g)?.length, 1);
await replace(editor, 'var total = 0\nfor i in 0..15000:\n    total += 1\nprint(total)\n');
await button('Re-record case 2').click();
await debug.getByText(/Recording limit reached/).waitFor();
assert.equal(await output.textContent(), '15000\n');
assert(await debug.evaluate(el => el.scrollWidth <= el.clientWidth));
await page.setViewportSize(desktop);
console.log('Debug follows one value across calls, keeps the selected case and locates a trap');

// The same bad edit should lead to the same explanation from every tool.
await replace(editor, 'let bad =' + alternatives);
await button('Stress').click();
await button('Start stress').click();
const solutionError = stress.getByRole('alert').getByRole('link').first();
assert.equal(await solutionError.getAttribute('href'), href);
await replace(editor, 'let bad =');
await button('Run all').click();
const status = page.getByRole('status');
const runError = status.filter({ hasText: /^error\[/ }).getByRole('link').first();
assert.equal(await runError.getAttribute('href'), href);
assert.equal(await button('Case 2: Error').getAttribute('aria-pressed'), 'true');
assert.equal(await input.inputValue(), '0');
await button('Case 1: Error').click();
assert.equal(await runError.getAttribute('href'), href);
await button('Copy C++').click();
assert.equal(await status.filter({ hasText: /^Not built/ }).getByRole('link').first().getAttribute('href'), href);
await replace(editor, 'print(42)');
await status.filter({ hasText: /^Not built/ }).waitFor({ state: 'hidden' });

// Use the guide's generator with both entries in one document.
const guide = readFileSync(new URL('../content/docs/guides/stress.mdx', import.meta.url), 'utf8');
const blocks = title => {
  const section = guide.split('## ' + title + '\n')[1].split('\n## ')[0];
  return [...section.matchAll(/^```[^\n]*\n([\s\S]*?)^```/gm)].map(match => match[1]);
};
const [body, preview] = blocks('Write a custom generator');
const [submission, bruteLoop] = blocks('Check a sum over subsets');
await replace(editor, [submission, bruteLoop, body].join('\n'));
await button('Stress').click();
await stress.getByRole('button', { name: /Go to masks/ }).waitFor();
await button('Preview input').click();
await button('Compare input').waitFor();
assert.equal(await generated.textContent(), preview);
await button('Compare input').click();
await stress.getByText('Outputs agree').waitFor();
assert.equal(await stress.locator('pre').filter({ hasText: /^13\s*$/ }).count(), 2);

// The selected target belongs to the document and is shared by Tests and Stress.
await page.goto(base + '/play/?example=divisors');
await button('Tests').click();
const tests = page.getByRole('region', { name: 'Tests' });
const chooseTarget = async (scope, target) => {
  await scope.getByRole('combobox', { name: 'Brute target' }).click();
  await page.getByRole('option', { name: target, exact: true }).click();
};
await chooseTarget(tests, 'triangle vs triangle_loop');
await button('Compare').click();
await tests.getByText('Outputs agree').waitFor();
await chooseTarget(tests, 'divisors vs divisors_slow');
await button('Compare').click();
await tests.getByText('Outputs differ · token 2').waitFor();
const expected = page.getByLabel('Expected output', { exact: true });
await expected.fill('official');
await button('Use brute output').click();
await button('Cancel').click();
assert.equal(await expected.inputValue(), 'official');
await button('Use brute output').click();
await button('Replace').click();
assert.equal(await expected.inputValue(), '45\n3\n');
await button('Stress').click();
assert.equal(await stress.getByRole('combobox', { name: 'Brute target' }).innerText(), 'divisors');
await button('Advanced').click();
await stress.getByLabel('Max cases').fill('1');
await button('Start stress').click();
await stress.getByText('Case limit reached').waitFor();
await button('Tests').click();
await button('Add case').click();
await input.fill('10');
await button('Run case 2').click();
await button('Case 2: Done').waitFor();
await expectStableLayout(page, ['#sample-input', '[aria-label="Run case 2"] button'], async () => {
  await button('Run brute').click();
  await tests.getByText('Brute output', { exact: true }).waitFor();
});
assert.equal(await tests.locator('pre:visible').first().textContent(), '55\n4\n');
console.log('Multiple targets, active input, saved expectations and finite runs');

await page.goto(base + '/docs/guides/tour');
const example = page.locator('.live-code').filter({ has: button('Run') }).first();
await example.getByRole('button', { name: 'Edit', exact: true }).click();
await replace(example.locator('.cm-content'), 'let bad =');
await example.getByRole('button', { name: 'Run', exact: true }).click();
assert.equal(await example.getByRole('status').getByRole('link').first().getAttribute('href'), href);
await replace(example.locator('.cm-content'), 'print("error[E0311]")');
await example.getByRole('status').waitFor({ state: 'hidden' });
await page.keyboard.press('ControlOrMeta+Enter');
await example.getByRole('status').filter({ hasText: 'error[E0311]' }).waitFor();
assert.equal(await example.getByRole('status').getByRole('link').count(), 0);

const rejected = page.getByText(/Wrong answer on test|Compile error|Runtime error on test/);
for (const id of ['halving-game', 'leaderboard', 'late-bus', 'scoreboard', 'echo-prefix']) {
  await page.goto(`${base}/learn/practice/${id}`);
  await page.evaluate((k) => localStorage.removeItem(k), `cp-solved:${id}`);
  await page.reload();
  await editor.waitFor();
  const submit = page.getByRole('button', { name: 'Submit' });
  await submit.click();
  await rejected.waitFor({ timeout: 30000 });
  if (id === 'halving-game') {
    const solution = page.locator('.cm-content').first();
    await replace(solution, 'let bad =');
    await submit.click();
    const failure = page.getByRole('alert').filter({ hasText: 'Compile error' });
    assert.equal(await failure.getByRole('link').first().getAttribute('href'), href);
    assert.equal(await page.getByText('All tests pass').count(), 0);
    if (process.env.LEARN_SHOTS) await page.screenshot({ path: `${process.env.LEARN_SHOTS}/compile.png` });
    await replace(solution, 'let n: Int = read()\nprint(1 / (n - n))');
    await submit.click();
    await page.getByText('Runtime error on test 1').waitFor();
    assert.equal(await status.getByRole('link', { name: /Explain R0203/ }).getAttribute('href'), '/errors/R0203');
  }
  assert.equal(await page.evaluate((id) => localStorage.getItem(`cp-solved:${id}`), id), null);
  await page.locator('.cm-content').first().click();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.insertText(readFileSync(new URL(`../content/practice/${id}/ref.cp`, import.meta.url), 'utf8'));
  await rejected.waitFor({ state: 'hidden' });
  await submit.click();
  await page.getByText('All tests pass').waitFor({ timeout: 30000 });
  await page.getByText('Accepted', { exact: true }).waitFor();
  await page.getByTitle('Reset', { exact: true }).click();
  await page.getByText('Solved previously').waitFor();
  assert.equal(await page.getByText('All tests pass').count(), 0);
  console.log(`${id}: starter rejected, reference accepted`);
}
const exercise = Promise.withResolvers();
await page.route('**/practice/odd-one-out/**', async (route) => {
  await exercise.promise;
  await route.continue();
});
await page.goto(`${base}/learn/`);
const progress = page.getByRole('region', { name: 'Practice progress' });
await progress.getByText(/^5 of \d+ problems solved/).waitFor();
const resume = progress.getByRole('link', { name: 'Continue: Odd one out' });
assert.match(await resume.getAttribute('href'), /\/practice\/odd-one-out\/?$/);
const download = page.waitForEvent('download');
await progress.getByRole('link', { name: 'Export', exact: true }).click();
const backup = await buffer(await (await download).createReadStream());
assert.deepEqual(JSON.parse(backup.toString()).solved.sort(), ['echo-prefix', 'halving-game', 'late-bus', 'leaderboard', 'scoreboard']);
await resume.click();
const loading = page.getByRole('status').filter({ hasText: 'Loading page' });
await loading.waitFor({ timeout: 2000 });
if (process.env.LEARN_SHOTS) await page.screenshot({ path: `${process.env.LEARN_SHOTS}/loading-learn.png` });
exercise.resolve();
await page.getByRole('button', { name: 'Submit' }).waitFor();
await loading.waitFor({ state: 'detached' });
await page.unroute('**/practice/odd-one-out/**');
await page.goto(`${base}/learn/`);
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
await rejected.waitFor();
await page.goto(`${base}/learn/start/`);
for (const [name, id, alias, destination] of [
  ['Java', 'java', 'addAll', 'list#listextend'],
  ['Python', 'python', 'append', 'list#listpush'],
  ['C++', 'cpp', 'min_element', 'seq#min'],
  ['Rust', 'rust', 'binary_search', 'seq#bsearch'],
]) {
  assert.match(await page.getByRole('link', { name, exact: true }).getAttribute('href'), new RegExp(`/learn/from/${id}/?$`));
  await page.getByRole('link', { name, exact: true }).click();
  await page.getByRole('link', { name: `Look up ${name} equivalents` }).click();
  const anchor = id === 'cpp' ? 'c-stl' : id;
  await page.waitForURL(`**/docs/ref/lib/inventory/#${anchor}`);
  await page.locator(`h2#${anchor}`).filter({ hasText: name }).waitFor();
  await page.waitForFunction(id => {
    const top = document.getElementById(id)?.getBoundingClientRect().top;
    return top >= 0 && top < innerHeight;
  }, anchor);
  const row = page.getByRole('row').filter({ has: page.getByText(alias, { exact: true }) });
  const link = row.getByRole('link').filter({ hasText: /\(/ }).first();
  const url = new URL(await link.getAttribute('href'), base);
  assert.equal(`${url.pathname.replace(/\/$/, '')}${url.hash}`, `/docs/ref/std/${destination}`);
  await page.goto(`${base}/learn/start/`);
}
await page.getByRole('link', { name: 'Java', exact: true }).click();
const quick = page.getByRole('region', { name: 'Quickstart progress' });
await quick.getByText('0 of 6 programs passed').waitFor();
if (process.env.LEARN_SHOTS) await page.screenshot({ path: `${process.env.LEARN_SHOTS}/quick-phone.png` });
const lessons = page.locator('main ol > li[id]');
assert.equal(await lessons.count(), 6);
for (let i = 0; i < 6; i++) {
  const lesson = lessons.nth(i);
  await lesson.getByRole('button', { name: 'Submit' }).click();
  await lesson.getByText('Accepted', { exact: true }).waitFor();
  await quick.getByText(`${i + 1} of 6 programs passed`).waitFor();
  if (i !== 0) continue;
  await page.reload();
  await quick.getByRole('link', { name: 'Continue: Pairs with a target sum' }).waitFor();
  for (const name of ['Python', 'Rust', 'C++']) {
    await page.getByRole('link', { name, exact: true }).click();
    await page.getByRole('heading', { name: `CP Lang for ${name} programmers` }).waitFor();
    await lesson.getByText('Solved previously').waitFor();
  }
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.reload();
  await quick.getByText('1 of 6 programs passed').waitFor();
  if (process.env.LEARN_SHOTS) await page.screenshot({ path: `${process.env.LEARN_SHOTS}/quick-desktop.png` });
  await quick.getByRole('link', { name: 'Continue: Pairs with a target sum' }).click();
  await page.waitForURL(/#2-pairs$/);
}
await quick.getByRole('link', { name: 'Try a practice problem' }).click();
await progress.getByText(/^7 of \d+ problems solved/).waitFor();
console.log('all quickstart programs passed, progress shared across languages and separate from practice');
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
