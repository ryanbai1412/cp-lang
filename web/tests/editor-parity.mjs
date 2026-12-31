// Enforces site/R23 (handbook/guidelines/site-checklist.md): a site editor
// edits as VS Code does by default. One row per behaviour a learner reaches for.
import { base, done, open, until } from "./browser.mjs";

const { page, errors } = await open();
const fails = [];
await page.emulateMedia({ colorScheme: "dark" });
await page.goto(base + "/play", { waitUntil: "networkidle" });
const editor = page.locator(".cm-content").first();
const text = () => editor.evaluate((e) => e.cmView?.view?.state.doc.toString() ?? e.innerText);
const reset = async (source) => {
  await editor.click();
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.insertText(source);
  await page.keyboard.press("Escape");
};
const row = async (name, source, keys, want) => {
  await reset(source);
  await keys();
  const got = (await text()).trimEnd();
  if (got !== want) fails.push(`${name}: got ${JSON.stringify(got)}, want ${JSON.stringify(want)}`);
};
const selectAll = () => page.keyboard.press("ControlOrMeta+A");

await row("( wraps the selection", "a + b", async () => (await selectAll(), await page.keyboard.type("(")), "(a + b)");
await row("[ wraps the selection", "a", async () => (await selectAll(), await page.keyboard.type("[")), "[a]");
await row("( closes itself", "", () => page.keyboard.type("f("), "f()");
await row(") types over its pair", "", () => page.keyboard.type("f()"), "f()");
await row("\" closes itself", "", () => page.keyboard.type('print("'), 'print("")');
await row("Ctrl+/ toggles a comment", "let x = 1", () => page.keyboard.press("ControlOrMeta+/"), "// let x = 1");

// The caret contrasts with the editor's background in the dark theme.
await reset("let x = 1");
await editor.click();
const caret = await page.evaluate(() => {
  const c = document.querySelector(".cm-cursor");
  if (!c) return null;
  const color = getComputedStyle(c).borderLeftColor;
  let el = c.closest(".cm-editor");
  let bg = "rgba(0, 0, 0, 0)";
  while (el && /rgba\(.*, 0\)|transparent/.test(bg)) (bg = getComputedStyle(el).backgroundColor), (el = el.parentElement);
  if (/rgba\(.*, 0\)|transparent/.test(bg)) bg = getComputedStyle(document.body).backgroundColor;
  const ctx = document.createElement("canvas").getContext("2d");
  const rgb = (c) => ((ctx.fillStyle = c), ctx.fillRect(0, 0, 1, 1), [...ctx.getImageData(0, 0, 1, 1).data]);
  return { color, bg, rgb: [rgb(color), rgb(bg)] };
});
// Any CSS colour (rgb, lab, oklch...) as its luminance, read back from a canvas.
const lum = (c) => {
  const [r, g, b] = c;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
if (!caret) fails.push("caret: no .cm-cursor drawn");
else if (Math.abs(lum(caret.rgb[0]) - lum(caret.rgb[1])) < 100) fails.push(`caret: ${caret.color} on ${caret.bg} is hard to see`);

// A single click formats, keeps the cursor inside the identifier, and undoes in one step.
const messy = "let  value=1\nprint( value )";
await reset(messy);
await page.keyboard.press("ControlOrMeta+Home");
for (let i = 0; i < 7; i++) await page.keyboard.press("ArrowRight");
const format = page.getByRole("button", { name: "Format" }).first();
await format.click();
if (!(await until(async () => (await text()).trimEnd() === "let value = 1\nprint(value)")))
  fails.push(`Format: got ${JSON.stringify(await text())}`);
await page.keyboard.insertText("X");
if (!(await text()).startsWith("let vaXlue = 1")) fails.push(`Format moved caret: ${JSON.stringify(await text())}`);
await page.keyboard.press("ControlOrMeta+z");
if (!(await text()).startsWith("let value = 1")) fails.push("Undo after Format also undid formatting");
await page.keyboard.press("ControlOrMeta+z");
if ((await text()).trimEnd() !== messy) fails.push("Format did not undo in a single step");

// A diagnostic's quick fix is a button on it: an std name used without its `use` gets one.
await reset("domain V = 0..3\nlet g: [V]List<V> = [[1], [0, 2], [1]]\nprint(odd_cycle(g) == None)");
const fix = page.locator(".cm-diagnosticAction", { hasText: "add use std.graph.{odd_cycle}" }).first();
for (let i = 0; i < 40 && !(await fix.isVisible()); i++) {
  await page.locator(".cm-lintRange-error").first().hover().catch(() => {});
  await page.waitForTimeout(250);
}
if (await fix.isVisible()) {
  await fix.click();
  await page.waitForTimeout(300);
  const fixed = await text();
  if (!fixed.startsWith("use std.graph.{odd_cycle}\n")) fails.push(`add-import button: got ${JSON.stringify(fixed)}`);
} else fails.push("add-import button: no `add use` button on the unknown name");

// An optional given for its value: the card says so in prose, each fix a row of the edit and
// when to pick it, none said twice, and the first one settles the program.
await reset("let xs = [3, 1, 2]\nprint(xs.max())");
const rows = page.locator(".cm-diag-fix");
for (let i = 0; i < 40 && !(await rows.first().isVisible()); i++) {
  await page.locator(".cm-lintRange-error").first().hover().catch(() => {});
  await page.waitForTimeout(250);
}
if (await rows.first().isVisible()) {
  const card = await page.locator(".cm-diag-card").first().innerText();
  const edits = await rows.locator("code").allInnerTexts();
  const reasons = await rows.locator(".cm-diag-when").allInnerTexts();
  if (reasons.join("|") !== "-1 when it is None|it is never None, and traps if it is") fails.push(`diagnostic card: reasons are ${JSON.stringify(reasons)}`);
  if (await page.locator(".cm-diag-line .cm-diag-label", { hasText: "help" }).count()) fails.push("diagnostic card repeats the fix as help");
  if (/`|help:/.test(card)) fails.push(`diagnostic card: raw message text in ${JSON.stringify(card)}`);
  if (edits.join() !== "xs.max() ?? -1,xs.max()!") fails.push(`diagnostic card: fixes are ${JSON.stringify(edits)}`);
  if (!(await page.locator(".cm-diag-why[href='/errors/E0606']").count())) fails.push("diagnostic card: no link to its code's page");
  await rows.first().click();
  await page.waitForTimeout(300);
  if (!(await text()).includes("print(xs.max() ?? -1)")) fails.push(`diagnostic fix: got ${JSON.stringify(await text())}`);
} else fails.push("diagnostic card: no fix rows on an optional that is printed");

// Find is the editor's, as in VS Code, not the browser's page search.
await reset("let ab = 1\nprint(ab)");
await page.keyboard.press("ControlOrMeta+f");
await page.waitForTimeout(200);
if (!(await page.locator(".cm-search").first().isVisible())) fails.push("find: Mod-f opens no editor search panel");
await page.keyboard.press("Escape");

// Completion offers an std name outside the module's view, and picking it brings its `use`:
// as an argument (a plain name) and as a call that opens its own parentheses (a snippet).
const program = "domain V = 0..3\nlet g: [V]List<V> = [[1], [0, 2], [1]]\n";
for (const [after, typed, name] of [["print(", "odd_cy", "odd_cycle"], ["let c = ", "odd_cy", "odd_cycle"]]) {
  await reset(program + after);
  await page.keyboard.press("ControlOrMeta+End");
  await page.keyboard.type(typed);
  const offer = page.locator(".cm-tooltip-autocomplete li", { hasText: name }).first();
  for (let i = 0; i < 40 && !(await offer.isVisible()); i++) await page.waitForTimeout(250);
  if (await offer.isVisible()) {
    await offer.click();
    await page.waitForTimeout(300);
    const got = await text();
    const fits = got.startsWith(`use std.graph.{${name}}\n`) && got.includes(after + name);
    if (!fits) fails.push(`auto-import completion of ${name}: got ${JSON.stringify(got)}`);
  } else fails.push(`auto-import completion: \`${typed}\` offers no \`${name}\``);
}

if (errors.length) fails.push(`page errors: ${errors.join("; ")}`);
for (const f of fails) console.error(`editor-parity: ${f}`);
console.log(`editor-parity: ${fails.length ? "FAIL" : "ok"}`);
await page.close();
done(fails.length ? 1 : 0);
