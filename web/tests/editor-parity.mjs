// Enforces site/R23 (handbook/guidelines/site-checklist.md): a site editor
// edits as VS Code does by default. One row per behaviour a learner reaches for.
import AxeBuilder from "@axe-core/playwright";
import { base, done, open, until } from "./browser.mjs";
import fixtures from "../../tests/keys/cases.cjs";

const { page, errors } = await open();
const fails = [];
await page.emulateMedia({ colorScheme: "dark" });
await page.goto(base + "/play", { waitUntil: "networkidle" });
const editor = page.locator(".cm-content").first();
const text = async () => (await editor.locator(".cm-line").allTextContents()).join("\n");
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

// Read the real browser selection, not a guessed caret at the end of trimmed text.
const cases = fixtures.cases();
const passed = [];
for (const c of cases) {
  const prior = fails.length;
  await reset(c.start.text);
  for (const _ of c.start.text.slice(c.start.at)) await page.keyboard.press("ArrowLeft");
  for (const key of c.keys) {
    if (key.length === 1) await page.keyboard.type(key);
    else await page.keyboard.press(key);
  }
  const at = await editor.evaluate(root => {
    const selection = root.ownerDocument.getSelection();
    if (!root.matches(":focus") || !selection?.isCollapsed || !root.contains(selection.focusNode)) return -1;
    let offset = 0;
    for (const line of root.querySelectorAll(".cm-line")) {
      if (line.contains(selection.focusNode)) {
        const range = root.ownerDocument.createRange();
        range.setStart(line, 0);
        range.setEnd(selection.focusNode, selection.focusOffset);
        return offset + range.toString().length;
      }
      offset += line.textContent.length + 1;
    }
    return -1;
  });
  const got = { text: await text(), at };
  if (got.text !== c.then.text || at !== c.then.at) {
    fails.push(`${c.cell}: got ${JSON.stringify(got)}, want ${JSON.stringify(c.then)}`);
  }
  if (await page.locator(".cm-tooltip-autocomplete:visible").count()) fails.push(`${c.cell}: unexpected completion`);
  if (fails.length === prior) passed.push(c.cell);
}
console.log(`Playground keys: ${passed.length}/${cases.length}`);
if (process.argv.includes("--keys-only")) {
  console.log("Playground cells " + JSON.stringify(passed));
  for (const failure of [...fails, ...errors]) console.error(failure);
  await page.close();
  done(fails.length || errors.length ? 1 : 0);
}
// One move: polling with hover() restarts CodeMirror's hover timer.
async function showError(word) {
  const mark = editor.locator(".cm-lintRange-error").filter({ hasText: word }).first();
  await mark.hover({ timeout: 10000 });
  await page.locator(".cm-diag-card").first().waitFor({ timeout: 5000 }).catch(async () => {
    throw new Error(`No diagnostic for ${word}: marks ${await editor.locator(".cm-lintRange-error").allTextContents()}, tooltips ${await page.locator(".cm-tooltip").allTextContents()}, errors ${errors}`);
  });
}

await row("( wraps the selection", "a + b", async () => (await selectAll(), await page.keyboard.type("(")), "(a + b)");
await row("[ wraps the selection", "a", async () => (await selectAll(), await page.keyboard.type("[")), "[a]");
await row("( closes itself", "", () => page.keyboard.type("f("), "f()");
await row(") types over its pair", "", () => page.keyboard.type("f()"), "f()");
await row("\" closes itself", "", () => page.keyboard.type('print("'), 'print("")');
const toggleComment = () => page.keyboard.press("ControlOrMeta+/");
await row("Mod+/ stays on the last line", "let x = 1", toggleComment, "// let x = 1");
await row("Mod+/ advances after both comment and uncomment without drifting", "abc\n// def\nghi", async () => {
  await page.keyboard.press("ControlOrMeta+Home");
  await page.keyboard.press("ArrowRight");
  await toggleComment();
  await toggleComment();
  await page.keyboard.insertText("!");
}, "// abc\ndef\ng!hi");
await row("undo restores the last toggled line and its caret", "abc\nd\nef", async () => {
  await page.keyboard.press("ControlOrMeta+Home");
  await page.keyboard.press("End");
  await toggleComment();
  await toggleComment();
  await page.keyboard.press("ControlOrMeta+z");
  await page.keyboard.insertText("!");
}, "// abc\nd!\nef");
await row("Mod+/ keeps a block selected for the next toggle", "a\nb\nc", async () => {
  await selectAll();
  await toggleComment();
  await toggleComment();
}, "a\nb\nc");
await row("Mod+/ toggles multiple cursors in place", "abc\ndef\nghi", async () => {
  await page.keyboard.press("ControlOrMeta+Home");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ControlOrMeta+Alt+ArrowDown");
  await toggleComment();
  await page.keyboard.insertText("!");
}, "// a!bc\n// d!ef\nghi");

// Indent cases use real Enter presses and a following token to check the caret.
const enter = () => page.keyboard.press("Enter");
await row("Enter splits a call at the current nesting level", "if ok:\n    tree.reroot()", async () => {
  await page.keyboard.press("ArrowLeft");
  await enter();
  await page.keyboard.insertText("op,");
  await enter();
  await page.keyboard.insertText("lift: f");
}, "if ok:\n    tree.reroot(\n        op,\n        lift: f\n    )");
for (const arrow of ["=>", "⇒"]) {
  await row(`${arrow} opens a block`, "match op:\n    Ask(i)", async () => {
    await page.keyboard.type(" " + arrow);
    await enter();
    await page.keyboard.type("x");
  }, `match op:\n    Ask(i) ${arrow}\n        x`);
}
for (const key of ["Backspace", "Shift+Tab"]) {
  await row(`${key} exits one block across a blank line`, "if a:\n    if b:\n        x", async () => {
    await enter();
    await page.keyboard.press(key);
    await enter();
    await page.keyboard.type("y");
  }, "if a:\n    if b:\n        x\n\n    y");
}
await row("typed indentation ends when leaving a block", "if a:", async () => {
  await enter();
  await page.keyboard.type("    x = 1");
  await enter();
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.type("enum Ev:");
  await enter();
  await page.keyboard.type("@tag");
}, "if a:\n    x = 1\nenum Ev:\n    @tag");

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
const program = "domain V = 0..3\nlet g: [V]List<V> = [[1], [0, 2], [1]]\n";
const graphCheck = program + "if odd_cycle(g) == None: print(1)";
await reset(graphCheck);
const fix = page.locator(".cm-diagnosticAction", { hasText: "add use std.graph.odd_cycle" }).first();
await showError("odd_cycle");
await fix.click({ timeout: 5000 });
if (!await until(async () => (await text()) === "use std.graph.odd_cycle\n" + graphCheck))
  fails.push(`add-import button: got ${JSON.stringify(await text())}`);
await editor.locator(".cm-lintRange-error").first().waitFor({ state: "hidden", timeout: 5000 });

// An optional given for its value: the card says so in prose, each fix a row of the edit and
// when to pick it, none said twice, and the first one settles the program.
// Hold only the code-action request until the reader has opened the error.
// Releasing it must fill the same card, without moving the pointer again.
await page.evaluate(() => {
  const post = Worker.prototype.postMessage;
  const pending = [];
  Worker.prototype.postMessage = function (...args) {
    if (args[0]?.lsp?.method === "textDocument/codeAction") pending.push(() => post.apply(this, args));
    else post.apply(this, args);
  };
  window.releaseFixes = () => {
    Worker.prototype.postMessage = post;
    for (const send of pending) send();
    if (!pending.length) throw new Error("no pending code actions");
  };
});
await reset("let xs = [3, 1, 2]\nprint(xs.max())");
const rows = page.locator(".cm-diag-fix");
await showError(/^xs\.max\(\)$/);
const why = page.locator(".cm-diag-why[href='/errors/E0606']");
await why.focus({ timeout: 5000 });
await page.evaluate(() => window.releaseFixes());
await rows.first().waitFor({ timeout: 5000 });
{
  const card = await page.locator(".cm-diag-card").first().innerText();
  const edits = await rows.locator("code").allInnerTexts();
  const reasons = await rows.locator(".cm-diag-when").allInnerTexts();
  if (reasons.join("|") !== "-1 when it is None|it is never None, and traps if it is") fails.push(`diagnostic card: reasons are ${JSON.stringify(reasons)}`);
  if (await page.locator(".cm-diag-line .cm-diag-label", { hasText: "help" }).count()) fails.push("diagnostic card repeats the fix as help");
  if (/`|help:/.test(card)) fails.push(`diagnostic card: raw message text in ${JSON.stringify(card)}`);
  if (edits.join() !== "xs.max() ?? -1,xs.max()!") fails.push(`diagnostic card: fixes are ${JSON.stringify(edits)}`);
  if (!(await why.evaluate((el) => document.activeElement === el))) fails.push("diagnostic update lost focus on Why?");
  await page.keyboard.press("Escape");
  await why.waitFor({ state: "hidden", timeout: 1000 });
  if (!(await editor.evaluate((el) => document.activeElement === el))) fails.push("Escape from Why? lost editor focus");
  await showError(/^xs\.max\(\)$/);
  await rows.first().click();
  if (!await until(async () => (await text()).includes("print(xs.max() ?? -1)")))
    fails.push(`diagnostic fix: got ${JSON.stringify(await text())}`);
}

// Find is the editor's, as in VS Code, not the browser's page search.
await reset("let ab = 1\nprint(ab)");
await page.keyboard.press("ControlOrMeta+f");
const search = page.locator(".cm-search").first();
await search.locator("[name=search]:focus").waitFor({ timeout: 5000 });
if (!await search.evaluate(panel => panel.closest(".cm-panels-top") && panel.clientHeight <= 48))
  fails.push("find: expected one compact row above the editor");
if (await search.locator("input[name=replace]").isVisible()) fails.push("find: replace started expanded");
await page.keyboard.type("ab");
await page.keyboard.press("Enter");
await editor.locator(".cm-searchMatch-selected").first().waitFor({ timeout: 5000 });
if (!/^[12] of 2$/.test(await search.getByRole("status").innerText())) fails.push("find: missing match position");
const viewport = page.viewportSize();
for (const [width, colorScheme] of [[1280, "dark"], [850, "light"], [390, "dark"]]) {
  await page.setViewportSize({ ...viewport, width });
  await page.emulateMedia({ colorScheme });
  await page.waitForSelector(`html.${colorScheme}`);
  const { violations } = await new AxeBuilder({ page }).include(".cm-search").withRules(["color-contrast"]).analyze();
  for (const issue of violations) fails.push(`find (${colorScheme}): ${issue.nodes.map(n => n.failureSummary)}`);
  const fits = await search.evaluate((panel) => {
    const field = panel.querySelector("[name=search]").getBoundingClientRect();
    const close = panel.querySelector("[name=close]").getBoundingClientRect();
    return panel.scrollWidth <= panel.clientWidth && field.right <= close.left;
  });
  if (!fits) fails.push(`find: controls overlap or overflow at ${width}px`);
  if (process.env.CARD_SHOTS) await search.screenshot({ path: `${process.env.CARD_SHOTS}/find-${width}.png` });
}
await page.setViewportSize(viewport);
await search.getByRole("button", { name: "Toggle replace" }).click();
await search.locator("input[name=replace]").pressSequentially("cd");
await search.locator("[name=replaceAll]").click();
if (await text() !== "let cd = 1\nprint(cd)") fails.push("find: Replace All missed a match");
await page.keyboard.press("Escape");
await page.locator(".cm-content:focus").first().waitFor({ timeout: 2000 });
await page.keyboard.press("ControlOrMeta+z");
if (await text() !== "let ab = 1\nprint(ab)") fails.push("find: Replace All did not undo in one step");

const xs = "var xs = [2, 1]\n";
const accept = async (name, key = "Enter", left = 0, explicit = true) => {
  for (let i = 0; i < left; i++) await page.keyboard.press("ArrowLeft");
  if (explicit) await page.keyboard.press("Control+Space");
  const selected = page.locator('.cm-tooltip-autocomplete [aria-selected="true"] .cm-completionLabel');
  await selected.filter({ hasText: new RegExp(`^${name}$`) }).waitFor({ timeout: 5000 }).catch(async () => {
    throw new Error(`expected ${name} at ${await text()}, selected ${await selected.allTextContents()}`);
  });
  await page.waitForTimeout(100); // CodeMirror ignores acceptance in the first 75 ms.
  await page.keyboard.press(key);
  if (!(await text()).includes(name)) throw new Error(`${key} did not accept ${name}: ${await text()}; ${errors}`);
};
await row("declaration keyword before a caseless type", "let n = 1\n", async () => {
  await page.keyboard.type("str");
  await accept("struct", "Tab", 0, false);
  await page.keyboard.type(" State:");
}, "let n = 1\nstruct State:");
await row("Enter after a complete type starts the next field", "struct State:\n    swaps: ", async () => {
  await page.keyboard.type("Bool");
  await accept("Bool", "Enter", 0, false);
  await page.keyboard.type("add: Int");
}, "struct State:\n    swaps: Bool\n    add: Int");
await row("Enter after an exact name with longer alternatives", "let count = 1\nlet counter = 2\nlet x = ", async () => {
  await page.keyboard.type("count");
  await page.locator(".cm-completionLabel").filter({ hasText: /^counter$/ }).first().waitFor({ timeout: 5000 });
  await accept("count", "Enter", 0, false);
  await page.keyboard.type("print(x)");
}, "let count = 1\nlet counter = 2\nlet x = count\nprint(x)");
await row("Enter on an exact trait still imports it", "impl ", async () => {
  await page.keyboard.type("Folds");
  await accept("Folds", "Enter", 0, false);
  await page.keyboard.type("<Int>");
}, "use std.algebra.Folds\nimpl Folds<Int>");
await row("Enter after a complete method still opens the call", xs + "xs.pus", async () => {
  await accept("push", "h");
  // Finishing an already selected method keeps the row live synchronously.
  // Waiting for a fresh menu here would hide a dropped Enter keystroke.
  if (await page.locator(".cm-tooltip-autocomplete-disabled").count()) fails.push("typing h disabled push");
  await enter();
  await page.keyboard.type("42");
}, xs + "xs.push(42)");
await row("Enter opens a method call", xs + "xs", async () => {
  await page.keyboard.type(".pus");
  await accept("push", "Enter", 0, false);
  await page.locator(".cm-signature-help").filter({ hasText: "push" }).waitFor({ timeout: 5000 }).catch(async () => {
    throw new Error(`no push signature at ${await text()}: ${await page.locator(".cm-signature-help").allTextContents()}`);
  });
  await page.keyboard.type("42).");
}, xs + "xs.push(42).");
await row("Tab skips an optional argument list", xs + "xs.sor", async () => {
  await accept("sort", "Tab");
  await page.keyboard.type(".");
}, xs + "xs.sort().");
await row("zero arguments", xs + "xs.po", async () => {
  await accept("pop");
  await page.keyboard.type("!");
}, xs + "xs.pop()!");
await row("getter alias", xs + "xs.siz", () => accept("len"), xs + "xs.len");
const mask = "domain B = 0..4\ntype A = B.subsets\nlet a = A.full\nlet found = a";
await row("discover membership through the open dot menu", mask, async () => {
  await page.keyboard.type(".");
  const menu = page.locator(".cm-tooltip-autocomplete");
  const contains = menu.locator("li").filter({ has: page.getByText("contains", { exact: true }) });
  await contains.locator(".cm-row-gloss").filter({ hasText: "b in s" }).waitFor({ timeout: 5000 });
  await page.keyboard.type("i");
  await menu.locator(".cm-completionLabel").filter({ hasText: /^into$/ }).waitFor({ timeout: 5000 });
  await page.keyboard.type("n");
  const alias = menu.locator('[aria-selected=true] .cm-row-alias').filter({ hasText: "operator in" });
  await alias.waitFor({ timeout: 5000 });
  if (process.env.CARD_SHOTS) await page.screenshot({ path: `${process.env.CARD_SHOTS}/membership.png` });
  await page.setViewportSize({ ...viewport, width: 375 });
  const card = page.locator(".cm-completionInfo .cm-hover-card");
  const fits = await until(async () => {
    const box = await card.boundingBox();
    return box && box.x >= 0 && box.x + box.width <= 375 &&
      await alias.evaluate(el => el.scrollWidth <= el.clientWidth && el.getBoundingClientRect().right <= innerWidth);
  });
  if (!fits) fails.push("membership: operator spelling or card clipped on phone");
  if (process.env.CARD_SHOTS) await page.screenshot({ path: `${process.env.CARD_SHOTS}/membership-phone.png` });
  await accept("contains", "Enter", 0, false);
  await page.keyboard.type("B(2)");
}, mask + ".contains(B(2))");
await page.setViewportSize(viewport);
await row("primitive static getter", "let limit = Int", async () => {
  await page.keyboard.type(".MA");
  await accept("MAX", "Enter", 0, false);
}, "let limit = Int.MAX");
await row("domain member in an array dimension", "domain I = 0..5\nvar a: [I.cu", () => accept("cuts", "Tab"), "domain I = 0..5\nvar a: [I.cuts");
const fn = "fn twice(x: Int) -> Int = 2 * x\nlet f = ";
await row("a function as a value", fn + "twic", () => accept("twice"), fn + "twice");
const point = "struct Point(coord: Int)\nlet p = Point(1)\np.";
await row("plain field", point + "coor", () => accept("coord"), point + "coord");
await row("nested method alias", xs + "print(xs.push_b)", async () => {
  await accept("push", "Enter", 1);
  await page.keyboard.type("1), 2");
}, xs + "print(xs.push(1), 2)");
await row("existing pair", xs + "xs.pus()", async () => {
  await accept("push", "Enter", 2);
  await page.keyboard.type("5).");
}, xs + "xs.push(5).");
await row("existing arguments", xs + "xs.pus(42)", () => accept("push", "Enter", 4), xs + "xs.push(42)");
await row("undo just the completion", xs + "xs.pus", async () => {
  await accept("push");
  await page.keyboard.press("ControlOrMeta+z");
}, xs + "xs.pus");

// The second import rewrites only the names. Undo restores both edits together.
const imported = "use std.graph.two_color  // keep }\n";
await row("group a second import", imported + program + "let c = odd_cy", async () => {
  await page.keyboard.press("Control+Space");
  const selected = page.locator('.cm-tooltip-autocomplete [aria-selected="true"]');
  await selected.locator(".cm-row-from").filter({ hasText: "std.graph" }).waitFor({ timeout: 5000 });
  await accept("odd_cycle", "Enter", 0, false);
  const grouped = "use std.graph.{odd_cycle, two_color}  // keep }\n";
  if ((await text()) !== grouped + program + "let c = odd_cycle") fails.push(`grouped import: ${await text()}`);
  await page.keyboard.press("ControlOrMeta+z");
}, imported + program + "let c = odd_cy");
// A bare function can be passed as a value. Import it without forcing a call.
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
    const fits = got.startsWith(`use std.graph.${name}\n`) && got.trimEnd().endsWith(after + name);
    if (!fits) fails.push(`auto-import completion of ${name}: got ${JSON.stringify(got)}`);
    await page.keyboard.press("ControlOrMeta+z");
    if ((await text()).trimEnd() !== program + after + typed) fails.push(`undo import of ${name}: ${await text()}`);
  } else fails.push(`auto-import completion: \`${typed}\` offers no \`${name}\``);
}

if (errors.length) fails.push(`page errors: ${errors.join("; ")}`);
for (const f of fails) console.error(`editor-parity: ${f}`);
console.log(`editor-parity: ${fails.length ? "FAIL" : "ok"}`);
await page.close();
done(fails.length ? 1 : 0);
