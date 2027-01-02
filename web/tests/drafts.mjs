// Enforces site/R12 (handbook/guidelines/site-checklist.md): an edit in the
// playground, an example or a practice problem survives a reload; Reset forgets it.
import { readFileSync } from "node:fs";
import { base, done, open, until } from "./browser.mjs";

const { page, errors } = await open();
const fail = (what) => {
  console.error(`drafts: ${what}`);
  done(1);
};
const editor = () => page.locator(".cm-content").first();
const text = () => editor().evaluate((e) => e.cmView?.view?.state.doc.toString() ?? e.innerText);
const mark = "// kept after reload";
async function resetPlayground() {
  await page.getByRole('button', { name: 'More actions' }).click();
  await page.getByRole('menuitem', { name: 'Reset code and cases' }).click();
}

await page.addInitScript(([before, stdin]) => {
  if (!location.pathname.startsWith('/play') || sessionStorage.migrated) return;
  sessionStorage.migrated = 'true';
  const hash = (s) => {
    let h = 0x811c9dc5;
    for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193);
    return (h >>> 0).toString(36);
  };
  localStorage.setItem(`cp-draft:${location.pathname}:src::${hash(before)}`, "print(123)");
  localStorage.setItem(`cp-draft:${location.pathname}:in:${before}:${hash(stdin)}`, "legacy input");
  localStorage.setItem(`cp-draft:${location.pathname}:brute:${before}:${hash('')}`, 'print(777)');
  const starter = 'let n = draw(1, 8)\nprint(n)\nprint([n] i => draw(1, 9))\n';
  localStorage.setItem(`cp-draft:${location.pathname}:generator:${before}:${hash(starter)}`, 'print(888)');
}, [readFileSync(new URL("../content/landing/hero/input.cp", import.meta.url), "utf8"), readFileSync(new URL("../content/landing/hero/input.in", import.meta.url), "utf8")]);
for (const path of process.env.PLAY_ONLY ? ["/play"] : ["/play", "/learn/practice/prime-count"]) {
  await page.goto(base + path, { waitUntil: path === "/play" ? "domcontentloaded" : "networkidle" });
  const before = path === "/play" ? readFileSync(new URL("../content/landing/hero/input.cp", import.meta.url), "utf8") : await text();
  if (path === "/play") {
    const input = page.getByLabel("Input", { exact: true });
    const stdin = readFileSync(new URL("../content/landing/hero/input.in", import.meta.url), "utf8");
    await until(async () => (await text()) === "print(123)");
    if (await text() !== "print(123)" || await input.inputValue() !== "legacy input") fail("legacy draft lost");
    await page.getByRole('button', { name: 'Stress', exact: true }).click();
    await page.getByText('Previous Stress drafts').click();
    for (const value of ['print(777)', 'print(888)']) await page.getByText(value, { exact: true }).waitFor();
    if (await text() !== 'print(123)') fail('migration changed the solution');
    await page.getByRole('button', { name: 'Tests', exact: true }).click();
    await resetPlayground();
    await page.getByText("Saved locally", { exact: true }).waitFor();
    await page.reload();
    if (await input.inputValue() !== stdin) fail("Reset brought back old stdin");
  }
  await editor().click();
  await page.keyboard.press("ControlOrMeta+End");
  await page.keyboard.insertText(`\n${mark}`);
  if (path === "/play") await page.getByText("Saved locally", { exact: true }).waitFor();
  else await until(() => page.evaluate((m) => Object.keys(localStorage).some((k) => k.startsWith("cp-draft:") && localStorage.getItem(k).includes(m)), mark));
  await page.reload({ waitUntil: path === "/play" ? "domcontentloaded" : "networkidle" });
  await until(async () => (await text()).includes(mark));
  if (!(await text()).includes(mark)) fail(`${path}: the edit is gone after a reload`);
  if (path === "/play") {
    await resetPlayground();
    await page.getByText("Saved locally", { exact: true }).waitFor();
  }
  else await page.getByTitle('Reset', { exact: true }).click();
  await page.reload({ waitUntil: path === "/play" ? "domcontentloaded" : "networkidle" });
  await until(async () => (await text()).trimEnd() === before.trimEnd());
  if ((await text()).includes(mark)) fail(`${path}: Reset did not forget the edit`);
  if ((await text()).trimEnd() !== before.trimEnd()) fail(`${path}: Reset did not bring back the starting text`);
}
{
  await page.goto(base + '/play/');
  const button = name => page.getByRole('button', { name, exact: true });
  const menu = name => page.getByRole('menuitem', { name, exact: true });
  const workspace = page.getByRole('complementary', { name: 'Workspace' });
  const fileList = () => workspace.getByRole('button', { name: /^Actions for / }).count();
  await button('Contest').waitFor();
  const count = await fileList();
  await button('New folder').click();
  const folderInput = page.getByLabel('Folder name', { exact: true });
  if (await folderInput.getAttribute('data-1p-ignore') === null || await folderInput.getAttribute('autocomplete') !== 'off')
    fail('folder name should opt out of identity autofill');
  await button('Cancel').click();
  await button('Load an example').click();
  await menu('No sentinels').click();
  await button('Save to workspace').waitFor();
  await editor().click();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.insertText('print(912)');
  await page.keyboard.press('ControlOrMeta+a');
  await editor().locator('.cm-line').first().click({ button: 'right', position: { x: 14, y: 8 } });
  await menu('Rename symbol').waitFor();
  if (!await menu('Copy').isEnabled()) fail('right-click lost selected code');
  // Keep the system clipboard untouched during the cut/paste round trip.
  await page.evaluate(() => {
    let content = '';
    Object.defineProperty(navigator, 'clipboard', { configurable: true, value: {
      writeText: async text => { content = text; },
      readText: async () => content,
    } });
  });
  await menu('Cut').click();
  await page.waitForFunction(() => !document.querySelector('.cm-content').textContent);
  await editor().press('Shift+F10');
  await menu('Paste').click();
  await page.waitForFunction(() => document.querySelector('.cm-content').textContent === 'print(912)');
  await page.evaluate(() => Reflect.deleteProperty(navigator, 'clipboard'));
  await editor().press('Shift+F10');
  await menu('Run').click();
  await page.locator('pre[role=status]').filter({ hasText: '912' }).waitFor();
  if (await fileList() !== count) fail('opening or editing an example added a file');
  await page.evaluate(() => localStorage.setItem('cp-editor-settings', JSON.stringify({ version: 1, formatOnSave: true })));
  await page.reload();
  await button('Contest').waitFor();
  if (await fileList() !== count || (await text()).includes('912')) fail('temporary example persisted');
  await button('Load an example').click();
  await menu('No sentinels').click();
  await button('Save to workspace').waitFor();
  await editor().click();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.insertText('let x=1');
  await page.keyboard.press('ControlOrMeta+s');
  await page.getByText('Saved locally', { exact: true }).waitFor();
  if (!await until(async () => (await text()).trim() === 'let x = 1')) fail('format on save did not run');
  await page.evaluate(() => localStorage.removeItem('cp-editor-settings'));
  await page.reload();
  await button('Contest').waitFor();
  if (await fileList() !== count + 1) fail('explicitly saved example missing');
  await button('Contest').click();
  await button('Codeforces ID').click();
  await page.getByLabel('Codeforces contest ID or URL').fill('2065');
  await page.getByLabel('Problem indices').fill('A B C1 C2');
  await button('Create').click();
  await page.keyboard.press('ControlOrMeta+p');
  await page.getByLabel('Find file').waitFor();
  const rows = page.locator('[data-result]');
  await rows.nth(1).hover();
  if (!await rows.evaluateAll(nodes => nodes.filter(n => n.getAttribute('aria-current') === 'true').length === 1 &&
    nodes[1].getAttribute('aria-current') === 'true' && nodes[0].getBoundingClientRect().bottom === nodes[1].getBoundingClientRect().top))
    fail('quick open hover gap or multiple highlighted rows');
  await page.keyboard.type('C2');
  await page.keyboard.press('Enter');
  await page.getByRole('link', { name: 'Open problem' }).and(page.locator('[href$="/problem/C2"]')).waitFor();
  const tabs = await page.getByLabel('Open files').boundingBox();
  const problemLink = await page.getByRole('link', { name: 'Open problem' }).boundingBox();
  if (problemLink.y >= tabs.y + tabs.height) fail('problem controls take an extra desktop row');
  await button('Copy C++').hover();
  const hint = page.getByRole('tooltip').filter({ hasText: 'judge' });
  if (await hint.isVisible()) fail('toolbar tooltip opened immediately');
  await hint.waitFor();
  await editor().click();
  await page.keyboard.insertText('print(42)');
  await page.getByLabel('Input', { exact: true }).fill('case two');
  const roles = '\n@alt(program)\nfn brute(): print(314)\n@gen fn input(): print(271)\n';
  await editor().focus();
  await page.keyboard.press('ControlOrMeta+End');
  await page.keyboard.insertText(roles);
  await button('Stress').click();
  await button('Start stress').waitFor();
  await button('Upsolve').click();
  await button('Actions for C2.cp').click();
  await menu('Rename').click();
  await page.getByLabel('File name', { exact: true }).fill('fast.cp');
  await button('Save').click();
  await button('Actions for fast.cp').click();
  await menu('Move to…').click();
  await page.getByRole('dialog').getByRole('button', { name: 'Workspace', exact: true }).click();
  const fast = workspace.getByRole('button', { name: 'fast.cp', exact: true });
  const contestFolder = button('CF 2065');
  await button('Actions for CF 2065').click();
  if (await page.getByRole('menuitem').evaluateAll(rows => rows.some(row => !row.querySelector('svg'))))
    fail('folder action missing icon');
  await menu('Folder details').click();
  await page.getByLabel('Folder URL').fill('https://codeforces.com/contest/2065');
  await page.getByLabel('Tags', { exact: true }).fill('weekend');
  await page.getByLabel('Notes', { exact: true }).fill('retry B');
  await button('Save').click();
  await button('Actions for CF 2065').click();
  await menu('New folder').click();
  await folderInput.fill('Practice notes');
  await button('Create').click();
  async function dragFile(target) {
    // Wait for the explorer to enter drag mode before releasing the pointer.
    await fast.hover();
    await page.mouse.down();
    const start = await fast.boundingBox();
    await page.mouse.move(start.x + 10, start.y + 5, { steps: 4 });
    await page.getByText('Move to workspace root').waitFor();
    if (target === contestFolder) {
      const nested = button('Practice notes');
      await nested.hover({ position: { x: 8, y: 8 } });
      await nested.hover();
      await workspace.locator('[data-drop-folder]').getByText('Practice notes').waitFor();
      if (await workspace.locator('[data-drop-folder]').getByText('B.cp').count()) fail('nested outline includes siblings');
    }
    // Chromium sends dragover on the second move over a drop target.
    await target.hover({ position: { x: 8, y: 8 } });
    await target.hover();
    if (target === contestFolder) {
      const outline = workspace.locator('[data-drop-folder]');
      await outline.getByRole('button', { name: 'B.cp', exact: true }).waitFor();
      if (await outline.evaluate(el => getComputedStyle(el).outlineStyle === 'none')) fail('folder outline missing');
    }
    await page.mouse.up();
  }
  await dragFile(contestFolder);
  await page.getByText('Moved fast.cp to CF 2065', { exact: true }).waitFor();
  await page.locator('[data-sonner-toast]').filter({ hasText: 'Moved fast.cp to CF 2065' }).getByRole('button', { name: 'Undo' }).click();
  await button('Actions for fast.cp').click();
  await menu('Move to…').click();
  const search = page.getByLabel('Find folder');
  await search.fill('2065');
  await search.press('Enter');
  await dragFile(page.getByText('Move to workspace root'));
  await contestFolder.click();
  await fast.waitFor();
  await contestFolder.click();
  await button('CF 2065C2').click();
  await page.getByLabel('Tags', { exact: true }).fill('implementation');
  await button('Save').click();
  await button('B.cp').click();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByRole('complementary', { name: 'Workspace' }).waitFor({ state: 'hidden' });
  await button('Toggle workspace').click();
  await page.getByRole('dialog', { name: 'Workspace' }).waitFor();
  await button('Contest').click();
  const contestDialog = page.getByRole('dialog', { name: 'New contest' });
  if (await contestDialog.evaluate(el => el.scrollWidth > el.clientWidth)) fail('mobile contest overflow');
  await page.keyboard.press('Escape');
  await button('Quick open').click();
  await page.keyboard.type('implementation');
  await page.keyboard.press('Enter');
  await page.getByText('print(42)', { exact: true }).waitFor();
  await page.getByRole('dialog', { name: 'Workspace' }).waitFor({ state: 'hidden' });
  if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)) fail('mobile workspace overflow');
  await page.setViewportSize({ width: 1280, height: 800 });
  await button('B.cp').first().click();
  if ((await text()).trim() || await page.getByLabel('Input', { exact: true }).inputValue()) fail('blank files shared state');
  await button('Stress').click();
  await button('Add brute').waitFor();
  if (await button('Start stress').count() || await button('Preview input').count()) fail('stress roles leaked into B');
  await button('Problems').click();
  const attempt = workspace.getByRole('button', { name: 'Attempt', exact: true }).first();
  const aligned = await attempt.evaluate(button => {
    const sibling = button.nextElementSibling;
    return Math.abs(sibling.getBoundingClientRect().top - button.getBoundingClientRect().top) < 1;
  });
  if (!aligned) fail('problem actions are misaligned');
  await page.getByRole('complementary', { name: 'Workspace' }).getByRole('button', { name: 'Upsolve', exact: true }).first().click();
  await button('CF 2065C2').click();
  await page.reload();
  await page.getByText('print(42)', { exact: true }).waitFor();
  await button('Actions for CF 2065').click();
  await menu('Open folder link').waitFor();
  await menu('Folder details').click();
  if (await page.getByLabel('Tags', { exact: true }).inputValue() !== 'weekend' ||
      await page.getByRole('textbox', { name: 'Notes' }).inputValue() !== 'retry B') fail('folder metadata lost');
  await button('Cancel').click();
  if (await page.getByLabel('Input', { exact: true }).inputValue() !== 'case two') fail('move lost sample');
  await button('Stress').click();
  if (!(await text()).includes(roles.trim())) fail('move lost stress roles');
  await button('Preview input').click();
  await button('Compare input').click();
  await page.getByText('Outputs differ · token 1').waitFor();
  if (await page.getByLabel('Generated input').textContent() !== '271\n') fail('wrong generator after move');
  await page.getByRole('region', { name: 'Stress' }).getByText('314', { exact: true }).waitFor();
  await button('Tried').click();
  await page.getByRole('menuitemradio', { name: 'Solved' }).click();
  await button('View in History').click();
  const version = page.getByLabel('Saved versions').getByRole('button', { pressed: true });
  await version.filter({ hasText: 'Marked solved · fast.cp' }).waitFor();
  await page.getByText('Matches your current file').waitFor();
  if (await button('Restore version').count()) fail('identical revision offers restore');
  await button('Save checkpoint').click();
  if (!(await version.innerText()).includes('Checkpoint'))
    fail('History did not select the new checkpoint');
  await page.keyboard.press('Escape');
  await button('Revisit').click();
  await button('Solved').click();
  await page.getByRole('menuitemradio', { name: 'Solved', checked: true }).click();
  if (await button('Revisit').getAttribute('aria-pressed') !== 'true') fail('reselecting Solved changed the bookmark');
  await button('Actions for fast.cp').click();
  await menu('Move to Trash').click();
  await button('Workspace actions').click();
  await menu('Trash').click();
  await button('Restore').click();
  await button('Files').click();
  await button('fast.cp').first().click();
  await page.getByText('print(42)', { exact: true }).waitFor();
  await button('Contest').click();
  await page.getByLabel('Contest name').fill('Practice');
  await page.getByLabel('Problem links').fill('https://cses.fi/problemset/task/1068/\nhttps://atcoder.jp/contests/abc350/tasks/abc350_a');
  await button('Create').click();
  await button('CSES 1068').waitFor();
  const entry = name => workspace.getByRole('button', { name, exact: true });
  await page.getByLabel('Open files').locator('[aria-pressed=true]').click({ button: 'right' });
  await menu('History').waitFor();
  await page.keyboard.press('Escape');
  await page.keyboard.press('ControlOrMeta+Shift+p');
  await page.getByLabel('Find command').fill('keyboard');
  await page.keyboard.press('Enter');
  await page.getByRole('dialog', { name: 'Keyboard shortcuts' }).waitFor();
  await page.keyboard.press('Escape');
  await page.keyboard.press('ControlOrMeta+Alt+n');
  await page.getByRole('dialog', { name: 'New file' }).waitFor();
  await page.keyboard.press('Escape');
  await entry('Practice').click();
  await button('New folder').click();
  const dialog = page.getByRole('dialog');
  await dialog.getByText('Workspace / Practice', { exact: true }).waitFor();
  if (await dialog.getByRole('combobox', { name: 'Folder' }).count()) fail('unexpected parent picker');
  await folderInput.fill('Notes');
  await button('Create').click();
  await entry('Notes').waitFor();
  await page.keyboard.press('ControlOrMeta+Alt+n');
  await dialog.getByText('Workspace / Practice / Notes', { exact: true }).waitFor();
  await page.getByLabel('File name', { exact: true }).fill('scratch');
  await button('Create').click();
  const scratch = entry('scratch.cp');
  await scratch.waitFor();
  if (await scratch.getAttribute('data-parent') !== await entry('Notes').getAttribute('data-entry'))
    fail('created file outside selected folder');
  await scratch.click({ button: 'right' });
  await menu('New folder').click();
  await dialog.getByText('Workspace / Practice / Notes', { exact: true }).waitFor();
  await page.keyboard.press('Escape');
  await workspace.locator('[data-workspace-root]').click({ button: 'right' });
  await menu('New file').click();
  await dialog.getByText('Workspace', { exact: true }).waitFor();
  await page.keyboard.press('Escape');
  await entry('C1.cp').press('F2');
  await page.getByRole('dialog', { name: 'Rename' }).waitFor();
  await page.keyboard.press('Escape');
  await entry('C1.cp').press('ArrowLeft');
  if (!await contestFolder.evaluate(el => document.activeElement === el)) fail('Left did not focus parent');
  await entry('C1.cp').press('Shift+ArrowUp');
  await workspace.getByText('2 selected').waitFor();
  await page.keyboard.press('Escape');
  await entry('Practice').press('Shift+F10');
  await menu('Folder details').waitFor();
  await page.keyboard.press('Escape');
  await entry('A.cp').first().click({ modifiers: ['ControlOrMeta'] });
  await entry('C1.cp').click({ modifiers: ['Shift'] });
  await workspace.getByText('3 selected').waitFor();
  await entry('C1.cp').click({ button: 'right' });
  await menu('Queue').click();
  await page.getByText('3 problems queued', { exact: true }).waitFor();
  await button('Problems').click();
  await entry('Upsolve').first().click();
  await workspace.getByText('3 problems', { exact: true }).waitFor();
  await entry('CF 2065C1').click({ button: 'right' });
  await menu('Edit problem').waitFor();
  await page.keyboard.press('Escape');
  await entry('CF 2065C1').press('ControlOrMeta+a');
  await workspace.getByText('3 selected').waitFor();
  await button('Actions').click();
  await menu('Unqueue').click();
  await workspace.getByText('0 problems').waitFor();
  await button('Files').click();
  await entry('A.cp').first().click({ modifiers: ['ControlOrMeta'] });
  await entry('C1.cp').click({ modifiers: ['ControlOrMeta'] });
  await workspace.getByText('2 selected').waitFor();
  await button('Actions').click();
  await menu('Move to Trash').click();
  await entry('C1.cp').waitFor({ state: 'hidden' });
  await page.locator('[data-sonner-toast]').filter({ hasText: '2 items moved to Trash' }).getByRole('button', { name: 'Undo' }).click();
  await entry('C1.cp').waitFor();
  await page.setViewportSize({ width: 390, height: 844 });
  await button('Create file').click();
  if (await page.getByRole('combobox', { name: 'Folder' }).count()) fail('unexpected parent picker');
  await page.getByLabel('File name', { exact: true }).fill('practice');
  await page.getByLabel('Problem URL', { exact: true }).fill('https://atcoder.jp/contests/abc350/tasks/abc350_a');
  await button('Create').click();
  await button('AtCoder abc350_a').waitFor();
  await button('Toggle workspace').click();
  await button('Workspace actions').click();
  await menu('Select items').click();
  await entry('C1.cp').click();
  await entry('fast.cp').click();
  await workspace.getByText('2 selected').waitFor();
  await button('Clear selection').click();
}
if (errors.length) fail(`page errors: ${errors.join("; ")}`);
console.log("drafts: reload, reset, contest files, mobile search, stress drafts and accepted revision passed");
done(0);
