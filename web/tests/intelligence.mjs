// Enforces site/R5, site/R6 (handbook/guidelines/site-checklist.md).
// Hover, completion and go to definition in a site editor come from the
// language server in the wasm build.
import { base, done, open, until } from "./browser.mjs";

const { page, errors } = await open();
const fail = (what) => {
  console.error(`intelligence: ${what}`);
  done(1);
};
await page.goto(base + "/play", { waitUntil: "networkidle" });
const source =
  "use std.segtree.*\nfn twice(x: Int) -> Int = 2 * x\nlet t = SegTree(min, [3, 1, 2])\nprint(twice(t.fold(0..2)))\nprint(t.)\n";
const editor = page.locator(".cm-content").first();
await editor.click();
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText(source);
await page.keyboard.press("Escape");
// The box of character `at` of the `nth` occurrence of `needle` in the editor.
const coords = (needle, nth = 0, at = 1) =>
  page.evaluate(
    ([needle, nth, at]) => {
      for (const line of document.querySelectorAll(".cm-content .cm-line")) {
        let i = -1;
        while ((i = line.textContent.indexOf(needle, i + 1)) >= 0) {
          if (nth-- > 0) continue;
          let target = i + at;
          const walk = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
          for (let n = walk.nextNode(); n; n = walk.nextNode()) {
            if (target < n.length) {
              const r = document.createRange();
              r.setStart(n, target);
              r.setEnd(n, target + 1);
              const b = r.getBoundingClientRect();
              return { x: b.left + 2, left: b.left, y: (b.top + b.bottom) / 2 };
            }
            target -= n.length;
          }
        }
      }
      return null;
    },
    [needle, nth, at],
  );
const selected = () =>
  page.evaluate(() => {
    const s = getSelection();
    const lines = [...document.querySelectorAll(".cm-content .cm-line")];
    return {
      text: s.toString(),
      line: lines.indexOf(s.anchorNode?.parentElement?.closest(".cm-line")) + 1,
    };
  });

const t = await coords("t.fold");
await page.mouse.move(t.x, t.y);
const hover = page.locator(".cm-tooltip-hover .cm-lsp-doc").first();
await hover.waitFor({ timeout: 30000 }).catch(() => fail("no hover on `t`"));
if (!/SegTree</.test(await hover.innerText()))
  fail(`hover on \`t\` says ${JSON.stringify(await hover.innerText())}`);
console.log("hover:", JSON.stringify((await hover.innerText()).split("\n")[0]));

const report = page.getByRole("dialog", { name: "Report editor issue" });
const details = report.getByLabel("Report details");
const reports = [];
const reportId = "abc123XYZ0";
const reportUrl = `${new URL(base).origin}/r/${reportId}`;
let reportStatus = 201;
await page.route("**/api/report", route => {
  reports.push(route.request().postDataJSON());
  return route.fulfill({ status: reportStatus, json: { id: reportId, url: `/r/${reportId}` } });
});
const capture = async () => {
  await page.keyboard.press("Alt+Shift+KeyR");
  await report.waitFor({ timeout: 3000 });
  return details.inputValue();
};
const playPath = await page.evaluate(() => location.pathname);
await page.evaluate(() => history.replaceState(null, "", "/p/privateXYZ?private=query#private-share"));
const snapshot = await capture();
if (!snapshot.includes(`Source:\n${source}`) || !snapshot.includes("Hover at 4:13") ||
    !snapshot.includes("SegTree<") || !snapshot.includes("Selection (line:column, UTF-16): *6:1") ||
    snapshot.includes("private") || !snapshot.includes("Settings:"))
  fail(`incomplete or unsafe hover report: ${snapshot}`);
await page.evaluate(path => history.replaceState(null, "", path), playPath);
await page.keyboard.press("Escape");
await report.waitFor({ state: "hidden" });
await page.locator(".cm-content:focus").waitFor({ timeout: 2000 }).catch(() => fail("closing the report lost editor focus"));

const fold = await coords("fold(");
await page.mouse.move(0, 0);
await hover.waitFor({ state: "hidden" });
// Moving the pointer across an identifier just before typing shouldn't
// bring up its docs under a stationary mouse after the hover delay.
await page.mouse.move(fold.x, fold.y);
await page.keyboard.type(" ");
await page.waitForTimeout(1500);
if (await hover.isVisible()) fail("a pending mouse hover opened after typing");
await page.keyboard.press("Backspace");
await page.mouse.move(0, 0);
await page.mouse.move(fold.x, fold.y);
await page
  .locator(".cm-tooltip-hover .cm-lsp-doc", {
    hasText: "The fold of the values",
  })
  .first()
  .waitFor({ timeout: 30000 })
  .catch(() => fail("hover on a std method shows no doc text"));
console.log("hover on fold shows its std doc");
// The hover card (handbook/design/ux/editor-hover.md): a head that says what the name is, its
// doc in labelled sections with code coloured, a Docs link in the foot, all inside the window.
const card = await page.evaluate(() => {
  const c = document.querySelector(".cm-tooltip-hover .cm-hover-card");
  if (!c) return null;
  const box = c.getBoundingClientRect();
  return {
    head: c.querySelector(".cm-card-head .cm-card-title")?.textContent ?? "",
    here: c.querySelector(".cm-card-here")?.textContent ?? "",
    summary: c.querySelector(".cm-card-summary")?.textContent ?? "",
    labels: [...c.querySelectorAll(".cm-card-label")].map((l) => l.textContent),
    coloured: c.querySelectorAll(".cm-card-example span[class]").length,
    docs: c.querySelector(".cm-card-foot a")?.getAttribute("href") ?? "",
    links: [...c.querySelectorAll("a")].map((a) => a.getAttribute("href")),
    inside: box.top >= 0 && box.bottom <= innerHeight && box.right <= innerWidth,
    raw: /\\\(|```|\]\(/.test(c.textContent),
  };
});
if (!card) fail("the hover on a std method is no card");
if (!/fn fold/.test(card.head)) fail(`the card's head is ${JSON.stringify(card.head)}`);
// What the call solved reads as the program writes types, with nothing only the checker names.
if (/:=|<error>|closure |\bT\d\b|\b_\d/.test(card.here)) fail(`the card's solved types read ${JSON.stringify(card.here)}`);
if (!card.summary) fail("the card has no summary under its head");
for (const label of ["Example", "Cost"])
  if (!card.labels.includes(label)) fail(`the card has no ${label} section: ${card.labels}`);
if (!card.coloured) fail("the card's example is not coloured");
if (!card.docs.startsWith("/docs/ref/std/")) fail(`the card's Docs link goes to ${JSON.stringify(card.docs)}`);
if (card.links.some((l) => !l?.startsWith("/"))) fail(`a card link leaves the site: ${card.links}`);
if (!card.inside) fail("the card runs off the window");
if (card.raw) fail("the card shows raw markup");
console.log("hover card:", card.labels.join(", "));
await page.mouse.move(0, 0);
const dot = await coords("t.)", 0, 2);
await page.mouse.click(dot.left + 0.5, dot.y);
await page.keyboard.press("Control+Space");
const menu = page.locator(".cm-tooltip-autocomplete").first();
const checkDivider = async (card) => {
  const obscured = await card.evaluate((el) => {
    const handle = document.querySelector('[data-slot="resizable-handle"]');
    if (!handle) return false;
    const { x, y, width, height } = handle.getBoundingClientRect();
    const box = el.getBoundingClientRect();
    const cx = x + width / 2, cy = y + height / 2;
    return cx > box.left && cx < box.right && cy > box.top && cy < box.bottom
      && !el.contains(document.elementFromPoint(cx, cy));
  });
  if (obscured) fail("the resize handle covers the card");
};
await menu
  .getByText("fold", { exact: true })
  .first()
  .waitFor({ timeout: 30000 })
  .catch(() => fail("no `fold` completion after `t.`"));
console.log("completion after `t.` offers fold");
// site/R6: a row says what the name gives, what it costs and what it does, and the
// selected row's card is the hover card (handbook/design/ux/editor-completion.md).
await menu.locator(".cm-row-cost .katex-html").first().waitFor();
const rows = await menu.locator("li").evaluateAll((lis) =>
  lis.map((li) => ({
    name: li.querySelector(".cm-completionLabel")?.textContent,
    cells: li.querySelectorAll(".cm-row-alias, .cm-row-gives, .cm-row-cost, .cm-row-gloss").length,
    gives: li.querySelector(".cm-row-gives")?.textContent ?? "",
    cost: li.querySelector(".cm-row-cost")?.innerText ?? "",
    clipped: ((c) => !!c && c.scrollWidth > c.clientWidth + 1)(li.querySelector(".cm-row-cost")),
    math: !!li.querySelector(".cm-row-cost math, .cm-row-cost .katex"),
    gloss: li.querySelector(".cm-row-gloss")?.textContent ?? "",
    left: [...li.children].map((c) => Math.round(c.getBoundingClientRect().left)).join(),
  })),
);
const foldRow = rows.find((r) => r.name === "fold");
if (rows.some((r) => r.cells !== 4)) fail("a completion row lacks a column");
if (new Set(rows.map((r) => r.left)).size !== 1) fail("completion columns do not line up");
if (!foldRow.gives) fail("the `fold` row has no result type");
if (!foldRow.math || /\\\(|\$/.test(foldRow.cost)) fail(`the \`fold\` row's cost is not math: ${foldRow.cost}`);
if (!foldRow.gloss) fail("the `fold` row has no gloss");
if (rows.some((r) => /[`\\]/.test(r.gloss))) fail("a gloss shows raw markup");
await menu.getByText("fold", { exact: true }).first().hover();
await page.keyboard.press("ArrowDown");
await page
  .locator(".cm-completionInfo .cm-hover-card .cm-card-title")
  .first()
  .waitFor({ timeout: 10000 })
  .catch(() => fail("the selected completion row has no card"));
// The card sits beside or under the list, never on a row.
const covers = await page.evaluate(() => {
  const box = (q) => document.querySelector(q).getBoundingClientRect();
  const [list, info] = [box(".cm-tooltip-autocomplete > ul"), box(".cm-completionInfo")];
  return info.left < list.right - 1 && list.left < info.right - 1 && info.top < list.bottom - 1 && list.top < info.bottom - 1;
});
if (covers) fail("the selected row's card covers the completion list");
if (rows.some((r) => r.clipped)) fail(`a row's cost is cut off: ${rows.find((r) => r.clipped).name}`);
console.log(`completion row: fold  ${foldRow.gives}  ${foldRow.cost}  ${foldRow.gloss}`);
const chosen = await menu.locator('[aria-selected="true"] .cm-completionLabel').innerText();
const completion = await capture();
if (!completion.includes(`Selected: ${chosen} ·`) || !completion.includes("Completion at") || !completion.includes("fold"))
  fail(`report lost the selected completion: ${completion}`);
await page.context().grantPermissions(["clipboard-read", "clipboard-write"], { origin: new URL(base).origin });
await details.fill("redacted");
await report.getByLabel("What happened?").fill("wrong row");
const download = page.waitForEvent("download", { timeout: 5000 });
await report.getByRole("button", { name: "Download" }).click();
const chunks = [];
for await (const chunk of await (await download).createReadStream()) chunks.push(chunk);
if (Buffer.concat(chunks).toString() !== "wrong row\n\nredacted") fail("download ignored redactions");
if (reports.length) fail("preview or download published a report");
await report.getByLabel("What happened?").press("Enter");
await report.getByText("Report link copied.").waitFor({ timeout: 3000 });
if (reports.length !== 1 || reports[0] !== "wrong row\n\nredacted") fail("upload ignored report edits");
if ((await page.evaluate(() => navigator.clipboard.readText())) !== reportUrl) fail("expected only a short report URL");
reportStatus = 503;
await details.fill("new details");
await report.getByRole("button", { name: "Copy report link" }).click();
await report.getByText(/Could not create a link/).waitFor({ timeout: 3000 });
if (await details.inputValue() !== "new details" || await report.getByLabel("What happened?").inputValue() !== "wrong row")
  fail("failed upload lost edits");
reportStatus = 201;
await report.getByLabel("What happened?").fill("  line 2  ");
await report.getByRole("button", { name: "Copy report link" }).click();
await report.getByText("Report link copied.").waitFor({ timeout: 3000 });
if (reports.at(-1) !== "  line 2  \n\nnew details") fail("retry changed the edited report");
await page.keyboard.press("Escape");
await report.waitFor({ state: "hidden" });
await page.keyboard.press("Escape");

// Over CDP a click's own modifiers don't reach the page; hold the key instead.
const ctrlClick = async ({ x, y }) => {
  await page.keyboard.down("Control");
  await page.mouse.click(x, y);
  await page.keyboard.up("Control");
};
const call = await coords("twice", 1);
const link = editor.locator(".cm-definition-link");
const checkLink = async (name) => {
  await link.filter({ hasText: name }).first().waitFor({ timeout: 10000 });
  if ((await link.allTextContents()).join("") !== name) fail(`wrong definition underline on ${name}`);
  if (!(await link.first().evaluate((el) => getComputedStyle(el).textDecorationLine.includes("underline"))))
    fail(`definition of ${name} has no visible underline`);
  if (await hover.isVisible()) fail("hover covers the definition preview");
};
await page.mouse.move(call.x, call.y);
await page.keyboard.down("Control");
await checkLink("twice");
await page.keyboard.up("Control");
await link.waitFor({ state: "detached" });
await page.keyboard.down("Meta");
await page.mouse.move(fold.x, fold.y);
await checkLink("fold");
const literal = await coords("[3, 1");
await page.mouse.move(literal.x, literal.y);
await link.waitFor({ state: "detached" });
await page.mouse.move(fold.x, fold.y);
await checkLink("fold");
await page.mouse.move(0, 0);
await link.waitFor({ state: "detached" });
await page.keyboard.up("Meta");
await ctrlClick(call);
let sel;
await until(async () => (sel = await selected()).text === "twice" && sel.line === 2, 15000);
if (sel.text !== "twice" || sel.line !== 2)
  fail(`ctrl-click on a call selected ${JSON.stringify(sel)}`);
console.log("go to definition selects `twice` on line 2");

const ty = await coords("SegTree(");
// A ctrl-click before the server answers opens nothing; the reader clicks again.
const opened = async (at) => {
  for (let i = 0; i < 3; i++) {
    const [tab] = await Promise.all([
      page.context().waitForEvent("page", { timeout: 15000 }),
      ctrlClick(at),
    ]).catch(() => []);
    if (tab) return tab;
  }
  return null;
};
const docs = (await opened(ty)) ?? fail("ctrl-click on a std name opened no page");
await docs.waitForLoadState("domcontentloaded");
// `SegTree(..)` calls the constructor, so its definition is `SegTree.new`'s docs.
// The dev server adds a trailing slash to a page's path; the built site does not.
if (!/\/docs\/ref\/std\/segtree\/?#segtreenew$/.test(docs.url()))
  fail(`std definition opened ${docs.url()}`);
console.log(
  "go to definition on SegTree opens",
  new URL(docs.url()).pathname + new URL(docs.url()).hash,
);
await docs.close();

// The card of the name last clicked stays while the pointer rests on it, and may cover `std`.
await page.mouse.move(0, 0);
await page.locator(".cm-hover-card").first().waitFor({ state: "detached", timeout: 5000 }).catch(() => {});
const index = (await opened(await coords("std"))) ?? fail("ctrl-click on the root `std` opened no page");
await index.waitForLoadState("domcontentloaded");
if (!new URL(index.url()).pathname.replace(/\/$/, "").endsWith("/docs/ref/std"))
  fail(`std root definition opened ${index.url()}`);
console.log("go to definition on the root `std` opens", new URL(index.url()).pathname);
await index.close();

await page.locator(".cm-content").first().click();
await page.keyboard.press("ControlOrMeta+End");
await page.keyboard.insertText("\nprint(twice(");
const sig = page.locator(".cm-signature-help");
await sig.waitFor({ timeout: 30000 }).catch(() => fail("no parameter hints after typing `twice(`"));
if ((await sig.locator("b").innerText()) !== "x: Int") fail(`parameter hints for \`twice(\` don't bold \`x: Int\`: ${await sig.innerHTML()}`);
console.log("parameter hints:", await sig.innerText());
const quiet = async (why) => {
  await page.waitForTimeout(400); // Past the signature debounce.
  if (await sig.isVisible()) fail(`${why}: ${await sig.innerText()}`);
};
await page.keyboard.press("Escape");
await sig.waitFor({ state: "hidden", timeout: 1000 });
await page.keyboard.type("1");
await quiet("typing the argument reopened a dismissed signature");
await page.keyboard.press("Control+Shift+Space");
await sig.filter({ hasText: "twice" }).waitFor({ timeout: 5000 });
await page.keyboard.press("Backspace");
await page.keyboard.press("Escape");
await quiet("a pending signature reopened after Escape");

// A block struct's signature only says `struct State`, not what to pass.
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText("struct State:\n    swaps: Bool\n    add: Int\nlet s = State(");
await quiet("a bare struct label opened at the call");
await page.keyboard.insertText("\n    false,\n    \n)");
await page.keyboard.press("ArrowUp");
await page.keyboard.press("End");
await quiet("a bare struct label covers the previous argument");

// Preserve parameter help at commas, not over a previous argument.
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText("fn add(x: Int, y: Int) -> Int = x + y\nprint(add(1, ");
await sig.locator("b").filter({ hasText: "y: Int" }).waitFor({ timeout: 5000 });
await page.keyboard.insertText("\n    ");
await quiet("parameter help covers the first argument on a new line");
await page.keyboard.press("Control+Shift+Space");
await sig.locator("b").filter({ hasText: "y: Int" }).waitFor({ timeout: 5000 });
await page.keyboard.type("2");
await quiet("parameter help stayed open over an expression");
await page.keyboard.press("Control+Shift+Space");
await sig.waitFor({ timeout: 5000 });
await editor.blur();
await quiet("parameter help stayed open after focus left the editor");
await editor.focus();

// A named argument can be out of order, and the next argument may already exist.
const rerootArgs = `domain V = 0..2
let adj: [V]List<V> = [[1], [0]]
let t = Rooted(adj, root: 0)
let sums = t.reroot(
    Monoid<(Int, Int)>.of(each(max, +)),
    `;
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText(`${rerootArgs}\n    finish: (s, u) => s\n)`);
await page.keyboard.press("ArrowUp");
await page.keyboard.press("ArrowUp");
await page.keyboard.press("End");
await quiet("bare indentation brought back the outer signature");
await page.keyboard.type("li");
await menu.locator('[aria-selected="true"] .cm-completionLabel')
  .filter({ hasText: /^lift:$/ }).waitFor({ timeout: 10000 });
await page.waitForTimeout(100); // CodeMirror ignores Enter for 75 ms as a menu opens.
await page.keyboard.press("Enter");
if (!(await editor.innerText()).includes("    lift: \n    finish: (s, u) => s"))
  fail("unexpected label edit " + JSON.stringify(await editor.innerText()));
await sig.locator("b").filter({ hasText: /^lift: \(T, V, V\) -> U/ }).waitFor({ timeout: 5000 });
const liftLine = editor.locator(".cm-line").filter({ hasText: "lift:" });
const belowLift = await until(async () => {
  const line = await liftLine.boundingBox();
  return (await sig.boundingBox()).y >= line.y + line.height;
}, 2000);
if (!belowLift) fail("named argument help covers the current or previous line");
await page.keyboard.insertText("(x: ");
await quiet("the lambda's type annotation reopened lift help");
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText(`${rerootArgs}finish: `);
await sig.locator("b").filter({ hasText: /^finish: \(U, V\) -> T/ }).waitFor({ timeout: 5000 });
await page.keyboard.press("Escape");
await quiet("Escape did not dismiss named argument help");
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText(`${rerootArgs}unknown: `);
await quiet("an unknown label showed a positional parameter");

// A std function's hints list its named options, as the language server's do.
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText("let a = [3, 1, 2]\nprint(a.sorted(");
await page.waitForFunction(() => /by/.test(document.querySelector(".cm-signature-help")?.textContent ?? ""), null, { timeout: 30000 })
  .catch(async () => fail(`parameter hints for \`sorted(\` don't list \`by:\`: ${await sig.innerText().catch(() => "none")}`));
console.log("std parameter hints:", await sig.innerText());
const signature = await capture();
if (!signature.includes("Signature at") || !signature.includes("by:")) fail(`missing parameter help: ${signature}`);
await page.keyboard.press("Escape");
await report.waitFor({ state: "hidden" });
await page.locator(".cm-content:focus").waitFor({ timeout: 2000 });
await page.keyboard.press("Escape");

// In a block lambda the outer signature belongs to its parameters, not to
// the lines where we write the body. A nested call still gets its own hint.
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText("let xs = [2, 1]\nlet ys = xs.map(x =>\n    let d = min(x, 1)\n    \n    d\n)");
for (const [needle, offset, name] of [["x =>", 0, "map"], ["x, 1", 3, "min"]]) {
  const pos = await coords(needle, 0, offset);
  await page.mouse.click(pos.x, pos.y);
  await sig.filter({ hasText: `fn ${name}` }).waitFor({ timeout: 5000 });
}
await page.keyboard.press("ArrowDown");
await sig.waitFor({ state: "hidden", timeout: 5000 })
  .catch(() => fail("outer signature covers a blank line in a multiline lambda"));

// A narrow sorting menu used to render cramped native MathML, then truncate
// the same cost twice (once under cost and again instead of a description).
for (const [width, colorScheme] of [[1280, "dark"], [390, "light"]]) {
  await page.setViewportSize({ width, height: 844 });
  await page.emulateMedia({ colorScheme });
  await editor.click();
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.insertText("var xs = [2, 3, 5, 8, 4]\nxs.so");
  await page.keyboard.press("Control+Space");
  const list = menu.locator(":scope > ul");
  await list.locator(".cm-completionLabel", { hasText: /^sorted_diff$/ }).waitFor();
  await list.locator(".cm-row-cost .katex-html").first().waitFor();
  await checkDivider(page.locator(".cm-completionInfo .cm-hover-card").first());
  await page.evaluate(() => document.fonts.ready);
  if (process.env.CARD_SHOTS) await page.screenshot({ path: `${process.env.CARD_SHOTS}/sort-${width}.png` });
  const bad = await list.evaluate((ul) => {
    const errors = [];
    if (ul.scrollWidth > ul.clientWidth + 1) errors.push("horizontal overflow");
    for (const li of ul.children) {
      const name = li.querySelector(".cm-completionLabel").textContent;
      const cost = li.querySelector(".cm-row-cost");
      const gloss = li.querySelector(".cm-row-gloss");
      if (cost.scrollWidth > cost.clientWidth + 1) errors.push(`${name}: clipped cost`);
      if (gloss.querySelector("math")) errors.push(`${name}: formula instead of description`);
      if (name === "sort" && !cost.querySelector(".katex-html .mop")) errors.push("log has no typeset operator");
    }
    return errors;
  });
  if (bad.length) fail(`${width}px: ${bad.join(", ")}`);
  await page.keyboard.press("Escape");
}
await page.setViewportSize({ width: 1280, height: 844 });

// A cost with a second formula for memory still occupies only the cost column.
for (const [prefix, name, description] of [
  ["is_perm", "is_permutation", /multiset/],
  ["stable_par", "stable_partition_in_place", /relative order/],
]) {
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.insertText(`var xs = [2, 3, 2]\nxs.${prefix}`);
  await page.keyboard.press("Control+Space");
  const item = menu.getByRole("option").filter({ has: page.locator(".cm-completionLabel", { hasText: name }) }).first();
  await item.locator(".cm-row-cost .katex-html").waitFor({ timeout: 5000 });
  const gloss = await item.locator(".cm-row-gloss").textContent();
  if (!description.test(gloss)) fail(`${name}: expected the operation in the row, saw ${gloss}`);
  await page.keyboard.press("Escape");
}

// A solved return type has the public fields, links and costs of its own declaration.
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText(`use std.graph.*
domain Node = 0..3
domain E = 0..2
let es: [E](u: Node, v: Node, w: Int) = [(u: 0, v: 1, w: 5), (u: 1, v: 2, w: 7)]
let p = dijkstra(Graph.directed(es), from: [(Node(0), 0)])
print(p.dist[2] ?? -1)
`);
await page.keyboard.press("Escape");
const show = async (word, selector) => {
  const at = await coords(word);
  const tip = page.locator(".cm-tooltip-hover .cm-hover-card").filter({ has: page.locator(selector) }).first();
  await page.mouse.move(0, 0);
  await page.mouse.move(at.x, at.y);
  await tip.waitFor({ timeout: 10000 }).catch(async () =>
    fail(`no ${selector} on ${word}: ${await hover.textContent({ timeout: 500 }).catch(() => "no card")}`));
  return tip;
};
const paths = await show("dijkstra", ".cm-card-owner");
if (await paths.locator(".cm-card-head").evaluate((head) => head.scrollHeight > head.clientHeight + 1))
  fail("the signature is clipped inside the card");
for (const name of ["WeightedNext", "Folds", "Paths", "Ord", "Clone"]) {
  if (!(await paths.locator(".cm-card-title a").getByText(name, { exact: true }).count()))
    fail(`missing signature link for ${name}`);
}
if (await paths.locator('.cm-card-title a[href$="/flow#arc"]').count()) fail("G.Arc points to std.flow");
const resultFields = paths.locator(".cm-card-fields").first();
const fieldNames = await resultFields.locator("dt a").allTextContents();
if (fieldNames.join() !== "dist,back") fail(`wrong public fields: ${fieldNames}`);
if (await resultFields.locator(".cm-card-field-type").first().textContent() !== "[Node]?Int")
  fail(`unsolved result: ${await paths.textContent()}`);
if (!/unreachable/.test(await resultFields.textContent()) || !/previous vertex/.test(await resultFields.textContent()))
  fail("the result does not explain both fields");
if ((await resultFields.locator(".cm-card-access").allTextContents()).join() !== "field · O(1),field · O(1)")
  fail("the cost of reading a field is missing");
for (const name of ["dist", "back", "path"]) {
  if (!(await paths.locator(`a[href="/docs/ref/std/graph#paths${name}"]`).count()))
    fail(`${name} does not link to Paths.${name}`);
}
if (await paths.locator('a[href$="/range#back"]').count()) fail("Paths.back points to std.range");
if (process.env.CARD_SHOTS) {
  await page.screenshot({ path: `${process.env.CARD_SHOTS}/dijkstra-signature.png` });
  await resultFields.evaluate((list) => list.scrollIntoView({ block: "center" }));
  await page.screenshot({ path: `${process.env.CARD_SHOTS}/dijkstra-fields.png` });
  await paths.locator(".cm-card-related").evaluate((list) => list.scrollIntoView({ block: "end" }));
  await page.screenshot({ path: `${process.env.CARD_SHOTS}/dijkstra-related.png` });
}
if (await paths.locator(".cm-card-examples pre").count() < 2) fail("missing alternative examples");
if (!(await paths.locator('.cm-card-related a[href="/docs/ref/std/graph#bfs"]').count()))
  fail("missing related algorithm");
// Links follow declarations inside this same hover. A failed request keeps
// the solved call in view, and Back restores the original scroll and details.
const panel = page.locator(".cm-tooltip-hover .cm-hover-card").first();
const field = resultFields.locator('a[href$="#pathsdist"]');
const tabs = page.context().pages().length;
const solved = await panel.locator(".cm-card-here").innerText();
await page.route("**/std-docs/cards/graph.json", (route) => route.abort(), { times: 1 });
await field.click({ timeout: 5000 });
await panel.getByRole("status").filter({ hasText: "retry" }).waitFor({ timeout: 5000 });
await field.click();
await panel.locator('.cm-card-foot a[href$="#pathsdist"]').waitFor({ timeout: 5000 });
if (!(await panel.locator(".cm-card-access").count()) || !/unreachable/.test(await panel.innerText()))
  fail("following Paths.dist lost the field docs or access cost");
const back = panel.getByRole("button", { name: "← Back" });
await back.click();
const related = panel.locator('.cm-card-related a[href$="#bfs"]');
await related.scrollIntoViewIfNeeded();
const scroll = () => panel.locator(".cm-card-content").evaluate((n) => n.scrollTop);
const before = await scroll();
await related.click();
await panel.locator(".cm-card-title").filter({ hasText: "fn bfs" }).waitFor({ timeout: 5000 });
await checkDivider(panel);
if (process.env.CARD_SHOTS) await page.screenshot({ path: `${process.env.CARD_SHOTS}/hover-bfs.png` });
await panel.locator('.cm-card-title a[href$="#paths"]').first().click();
await panel.locator('.cm-card-foot a[href$="#paths"]').waitFor({ timeout: 5000 });
await back.click();
await panel.locator('.cm-card-foot a[href$="#bfs"]').waitFor({ timeout: 5000 });
await page.keyboard.press("Alt+ArrowLeft");
if ((await panel.locator(".cm-card-here").innerText()) !== solved || Math.abs(await scroll() - before) > 2)
  fail("Back lost the solved call or the scroll position");
if (page.context().pages().length !== tabs || !page.url().includes("/play")) fail("following a hover link left the editor");
await page.keyboard.press("Escape");
await panel.waitFor({ state: "hidden", timeout: 1000 });
if (!(await editor.evaluate((e) => e === document.activeElement))) fail("Escape in a hover link didn't return focus to the editor");
console.log("hover: retry, field, related algorithm, type and Back stay inside the card");

// Keyboard entry must work even with the pointer parked outside the editor.
await page.mouse.move(0, 0);
await page.keyboard.press("ControlOrMeta+Home");
for (let i = 0; i < 4; i++) await page.keyboard.press("ArrowDown");
for (let i = 0; i < 10; i++) await page.keyboard.press("ArrowRight");
const caret = () => page.evaluate(() => {
  const s = document.getSelection();
  const range = document.createRange();
  range.selectNodeContents(document.querySelector(".cm-content"));
  range.setEnd(s.anchorNode, s.anchorOffset);
  return range.toString();
});
const original = await caret();
const inspection = page.locator(".cm-inspection");
await page.keyboard.press("Shift+F1");
await page.keyboard.press("Escape");
await inspection.waitFor({ state: "detached", timeout: 1000 });
await page.keyboard.press("Shift+F1");
await inspection.locator(".cm-card-title").filter({ hasText: "fn dijkstra" }).waitFor({ timeout: 5000 });
await page.keyboard.press("Tab");
if (!(await inspection.locator("a:focus").count())) fail("Tab didn't reach a type in the card");
await page.keyboard.press("Enter");
await inspection.getByRole("button", { name: "← Back" }).waitFor({ timeout: 5000 });
await page.keyboard.press("Alt+ArrowLeft");
await inspection.locator(".cm-card-title").filter({ hasText: "fn dijkstra" }).waitFor({ timeout: 1000 });
await page.keyboard.press("Escape");
await inspection.waitFor({ state: "detached", timeout: 1000 });
if (!(await editor.evaluate((el) => el === document.activeElement)) || await caret() !== original)
  fail("keyboard documentation lost the caret");

const dist = await show("dist[", ".cm-card-head .cm-card-access");
if (!/unreachable/.test(await dist.textContent())) fail("dist lacks its own explanation");
if (await dist.locator(".cm-card-foot a").getAttribute("href") !== "/docs/ref/std/graph#pathsdist")
  fail("dist links to the wrong declaration");
console.log("Dijkstra and its result have typed, linked fields");
await page.mouse.move(0, 0);

// A bound in a generic signature opens the trait, not a new tab. The fenced
// example belongs in the code section, not repeated as raw Markdown in prose.
await editor.click();
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText(`domain V = 0..2
let adj: [V]List<V> = [[1], [0]]
let t = Rooted(adj, root: 0)
let sizes = t.reroot(+, finish: (s, _) => s + 1)
`);
await page.keyboard.press("Escape");
const fromOp = '.cm-card-title a[href$="/algebra#fromop"]';
const reroot = await show("reroot(", fromOp);
const contents = await reroot.textContent();
if (contents.includes("```") || contents.split("each(+, +)").length !== 2 ||
    !(await reroot.locator(".cm-card-example").first().innerText()).includes("each(+, +)"))
  fail("reroot example missing, repeated or rendered as prose");
await reroot.locator(fromOp).click();
await panel.locator(".cm-card-title").filter({ hasText: "trait FromOp" }).waitFor({ timeout: 5000 });
await back.click();
await reroot.waitFor({ timeout: 5000 });
if (page.context().pages().length !== tabs) fail("the FromOp bound opened a new tab");
await page.keyboard.press("Escape");
await page.mouse.move(0, 0);

await editor.click();
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText("use std.graph.*\ndijks");
await page.keyboard.press("Control+Space");
const info = page.locator(".cm-completionInfo .cm-hover-card").first();
await info.locator('.cm-card-title a[href$="#paths"]').first().click({ timeout: 5000 });
await info.locator('.cm-card-foot a[href$="#paths"]').waitFor({ timeout: 5000 });
await info.getByRole("button", { name: "← Back" }).click();
await info.locator(".cm-card-title").filter({ hasText: "fn dijkstra" }).waitFor({ timeout: 5000 });
if (!(await editor.evaluate((e) => e === document.activeElement))) fail("card navigation stole completion focus");
await page.keyboard.press("Escape");

// The type and all three fields are declared on one line in std.ranges.
await editor.click();
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText(`use std.ranges.*
let b: Bounds<Int> = ..=5
print(b.lo ?? 0, b.hi ?? 0)
if b.hi_in: print(1)
`);
await page.keyboard.press("Escape");
for (const [word, anchor] of [["Bounds", "bounds"], ["lo ", "boundslo"], ["hi ", "boundshi"], ["hi_in", "boundshi_in"]]) {
  await page.mouse.move(0, 0);
  await page.locator(".cm-tooltip-hover").waitFor({ state: "hidden" });
  const tip = await show(word, ".cm-card-foot a");
  const href = await tip.locator(".cm-card-foot a").getAttribute("href");
  if (href !== `/docs/ref/std/ranges#${anchor}`) fail(`${word} opens ${href} instead of #${anchor}`);
}
await page.mouse.move(0, 0);

// Ctrl/Cmd-click on a search result opens it in a new tab.
await page.keyboard.press("ControlOrMeta+k");
await page.keyboard.insertText("SegTree");
const result = page.locator("#fd-search-list [role=option]").first();
await result.waitFor({ timeout: 30000 }).catch(() => fail("search for SegTree shows no result"));
const here = page.url();
const [tab] = await Promise.all([
  page.context().waitForEvent("page", { timeout: 15000 }),
  result.click({ modifiers: ["ControlOrMeta"] }),
]).catch(() => fail("ctrl-click on a search result opened no tab"));
await tab.waitForLoadState("domcontentloaded");
if (!new URL(tab.url()).pathname.startsWith("/docs/")) fail(`search result tab opened ${tab.url()}`);
if (page.url() !== here) fail(`ctrl-click on a search result also navigated this tab to ${page.url()}`);
console.log("ctrl-click on a search result opens", new URL(tab.url()).pathname);
await tab.close();
await page.keyboard.press("Escape");

// A guide's block becomes an editor on Edit, with the same intelligence.
await page.goto(base + "/docs/guides/tour", { waitUntil: "networkidle" });
await page
  .locator(".live-code")
  .first()
  .getByRole("button", { name: "Edit" })
  .click();
const block = page.locator(".live-code .cm-content").first();
await block
  .waitFor({ timeout: 10000 })
  .catch(() => fail("Edit on a guide block shows no editor"));
await block.click();
await page.keyboard.press("ControlOrMeta+End");
await page.keyboard.insertText("\nprint(ma");
await page.keyboard.press("Control+Space");
await page
  .locator(".cm-tooltip-autocomplete")
  .getByText("max", { exact: true })
  .first()
  .waitFor({ timeout: 30000 })
  .catch(() => fail("no completion in an edited guide block"));
console.log("a guide block edits in place, with completion");
// Another library's name offers ours, and the row says whose name it was.
await page.keyboard.press("Escape");
await page.keyboard.insertText(")\nprint(lower_b");
await page.keyboard.press("Control+Space");
const ours = page.locator(".cm-tooltip-autocomplete li", {
  has: page.locator(".cm-completionLabel", { hasText: /^first_ge$/ }),
});
await ours
  .first()
  .waitFor({ timeout: 30000 })
  .catch(() => fail("typing `lower_b` offers no `first_ge`"));
const whose = await ours.first().locator(".cm-row-alias").textContent().catch(() => "");
if (whose !== "C++ lower_bound") fail(`the \`first_ge\` row names ${JSON.stringify(whose)}`);
await ours.first().click();
const written = await page.evaluate(() => document.activeElement.closest(".cm-editor")?.querySelector(".cm-content").innerText ?? "");
if (!/print\(first_ge/.test(written) || /lower_b/.test(written))
  fail(`accepting it wrote ${JSON.stringify(written.slice(-80))}`);
console.log("typing `lower_b` offers first_ge, marked C++ lower_bound");

// Reports use the current document and input, not the initial shared program.
await page.goto(base + "/play", { waitUntil: "networkidle" });
await editor.click();
await page.keyboard.press("ControlOrMeta+A");
await page.keyboard.insertText("prnt(42)");
await page.keyboard.press("Escape");
await page.locator(".cm-lint-marker-error").first().waitFor({ timeout: 10000 });
await editor.locator(".cm-lintRange-error").first().hover();
await page.locator(".cm-diag-card").first().waitFor({ timeout: 5000 });
const diagnostic = await capture();
if (!diagnostic.includes("Diagnostic at") || !diagnostic.includes("prnt")) fail(`missing diagnostic: ${diagnostic}`);
const input = page.getByLabel("Input", { exact: true });
// Move focus as soon as the modal leaves, before deferred focus restoration.
await input.evaluate(field => {
  const dialog = document.querySelector('[role="dialog"]');
  const observer = new MutationObserver(() => {
    if (dialog.isConnected) return;
    observer.disconnect();
    field.focus();
  });
  observer.observe(document.body, { childList: true, subtree: true });
});
await page.keyboard.press("Escape");
await report.waitFor({ state: "hidden" });
if (!await input.evaluate(field => field === document.activeElement)) fail("closing Report stole focus back from Input");
await input.fill("sample123");
await page.keyboard.press("Alt+Shift+KeyR");
if (await report.isVisible()) fail("editor shortcut stole a key from the input field");
const reportButton = page.getByRole("button", { name: "Report editor issue" });
const shortcut = await page.evaluate(() => /Mac|iPhone|iPad/.test(navigator.platform) ? "Shift+Option+R" : "Shift+Alt+R");
const reportTip = page.getByRole("tooltip").filter({ hasText: shortcut });
await reportButton.hover();
await reportTip.waitFor({ timeout: 3000 });
await page.mouse.move(0, 0, { steps: 10 });
await reportTip.waitFor({ state: "hidden", timeout: 3000 });
await reportButton.focus();
await reportTip.waitFor({ timeout: 3000 });
await reportButton.click();
const fromButton = await details.inputValue();
if (!fromButton.includes("error 1:1") || !fromButton.includes("Input:\nsample123") || !fromButton.includes("Source:\nprnt(42)"))
  fail(`toolbar report: ${fromButton}`);
await page.evaluate(() => Object.defineProperty(navigator, "clipboard", { configurable: true, value: undefined }));
await page.keyboard.type("typo");
await page.keyboard.press("Enter");
await report.getByText(/Clipboard unavailable/).waitFor({ timeout: 3000 });
await page.waitForFunction(() => {
  const el = document.activeElement;
  return el instanceof HTMLInputElement && el.selectionStart === 0 && el.selectionEnd === el.value.length;
}, null, { timeout: 2000 });
if (await report.getByLabel("Report link").inputValue() !== reportUrl || reports.at(-1) !== `typo\n\n${fromButton}`)
  fail("clipboard fallback did not select the link to the edited report");
await page.keyboard.press("Escape");
await report.waitFor({ state: "hidden" });

// A std reference example is an editor where it stands, with the language server's hover (site/R21).
await page.goto(base + "/docs/ref/std/sparse", { waitUntil: "networkidle" });
const example = page.locator(".cm-editor", { hasText: "SparseTable(min" }).first();
await example
  .scrollIntoViewIfNeeded({ timeout: 10000 })
  .catch(() => fail("the std reference example is not an editor"));
// Hover loads the compiler only once the reader works in the editor.
await example.locator(".cm-content").click();
const sparse = await coords("SparseTable(min", 0, 2);
const typed = page.locator(".cm-tooltip-hover .cm-lsp-doc", { hasText: "SparseTable" }).first();
for (let i = 0; i < 30 && !(await typed.isVisible()); i++) {
  await page.mouse.move(0, 0);
  await page.mouse.move(sparse.x, sparse.y);
  await typed.waitFor({ timeout: 1000 }).catch(() => {});
}
if (!(await typed.isVisible())) fail("hover in a std reference example shows no type");
console.log("std reference example hovers:", JSON.stringify((await typed.innerText()).split("\n")[0]));
if (errors.length) fail(`page errors: ${errors.join("; ")}`);
await page.close();
done(0);
