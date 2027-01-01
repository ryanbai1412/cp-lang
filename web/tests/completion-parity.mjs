// Replay the native cursor fixtures (cpl-cases-bin/tests/editor_cursor.rs) in
// Play. The compiler checks exact ranks and empty results. The editor must
// actually display the expected names, even after client-side filtering.
import { readdirSync, readFileSync } from "node:fs";
import { base, done, open } from "./browser.mjs";

const dir = new URL("../../tests/editor/complete/", import.meta.url);
function* contexts() {
  for (const file of readdirSync(dir).filter(name => name.endsWith(".cp")).sort()) {
    const source = readFileSync(new URL(file, dir), "utf8");
    const expected = new Map();
    const code = source.replace(/^\/\/ expect(?: (\d+))?: (.+)$/gm, (_, id, labels) => {
      expected.set(id ?? "", labels.replace(/ \.\.\.$/, ""));
      return "";
    }).replace(/^\/\/ expect-diags:.*$/gm, "").trimEnd() + "\n";
    for (const cursor of code.matchAll(/‸(\d*)/g)) {
      const labels = expected.get(cursor[1]);
      const name = file + "#" + cursor[1];
      if (!labels) throw new Error("No native expectations for " + name);
      if (labels === "nothing") continue;
      const before = code.slice(0, cursor.index).replace(/‸\d*/g, "");
      const after = code.slice(cursor.index).replace(/‸\d*/g, "");
      yield { name, before, after, want: labels.split(", ") };
    }
  }
}

const { page, errors } = await open();
await page.goto(base + "/play", { waitUntil: "networkidle" });
await page.locator(".cm-content").first().click();
const menu = page.locator(".cm-tooltip-autocomplete:not(.cm-tooltip-autocomplete-disabled) .cm-completionLabel");
let count = 0;
const misses = [];
for (const { name, before, after, want } of contexts()) {
  // Insert the suffix first so the caret ends up at the fixture's cursor.
  await page.keyboard.press("Escape");
  await page.keyboard.press("ControlOrMeta+A");
  await page.keyboard.insertText(after);
  await page.keyboard.press("ControlOrMeta+Home");
  const dot = before.endsWith(".");
  await page.keyboard.insertText(dot ? before.slice(0, -1) : before);
  await page.keyboard.press("Escape");
  if (dot) await page.keyboard.type(".");
  else await page.keyboard.press("Control+Space");
  await menu.first().filter({ hasText: want[0] }).waitFor({ timeout: 5000 }).catch(() => {});
  const offered = await menu.allTextContents();
  const source = await page.locator(".cm-content").first().locator(".cm-line").allTextContents();
  if (source.join("\n") !== before + after) misses.push(`${name}: the editor changed the source`);
  if (want.some((label, i) => offered[i] !== label)) {
    misses.push(`${name}: expected ${want}, offered ${offered.slice(0, 8)}`);
  }
  count++;
}
for (const problem of [...misses, ...errors]) console.error(problem);
console.log(`completion-parity: ${count} native contexts, ${misses.length} misses`);
done(!count || misses.length || errors.length ? 1 : 0);
