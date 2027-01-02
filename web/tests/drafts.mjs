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

for (const path of ["/play", "/learn/practice/prime-count"]) {
  await page.goto(base + path, { waitUntil: "networkidle" });
  const before = await text();
  if (path === "/play") {
    const input = page.getByLabel("Input", { exact: true });
    const stdin = await input.inputValue();
    await page.evaluate(([before, stdin]) => {
      const hash = (s) => {
        let h = 0x811c9dc5;
        for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 0x01000193);
        return (h >>> 0).toString(36);
      };
      localStorage.setItem(`cp-draft:${location.pathname}:src::${hash(before)}`, "print(123)");
      localStorage.setItem(`cp-draft:${location.pathname}:in:${before}:${hash(stdin)}`, "legacy input");
    }, [readFileSync(new URL("../content/landing/hero/input.cp", import.meta.url), "utf8"), stdin]);
    await page.reload({ waitUntil: "networkidle" });
    await until(async () => (await text()) === "print(123)");
    if (await text() !== "print(123)" || await input.inputValue() !== "legacy input") fail("legacy draft lost");
    await resetPlayground();
    await page.reload({ waitUntil: "networkidle" });
    if (await input.inputValue() !== stdin) fail("Reset brought back old stdin");
  }
  await editor().click();
  await page.keyboard.press("ControlOrMeta+End");
  await page.keyboard.insertText(`\n${mark}`);
  await until(() => page.evaluate((m) => Object.keys(localStorage).some((k) => k.startsWith("cp-draft:") && localStorage.getItem(k).includes(m)), mark));
  await page.reload({ waitUntil: "networkidle" });
  await until(async () => (await text()).includes(mark));
  if (!(await text()).includes(mark)) fail(`${path}: the edit is gone after a reload`);
  if (path === "/play") await resetPlayground();
  else await page.getByTitle('Reset', { exact: true }).click();
  await page.reload({ waitUntil: "networkidle" });
  await until(async () => (await text()).trimEnd() === before.trimEnd());
  if ((await text()).includes(mark)) fail(`${path}: Reset did not forget the edit`);
  if ((await text()).trimEnd() !== before.trimEnd()) fail(`${path}: Reset did not bring back the starting text`);
}
if (errors.length) fail(`page errors: ${errors.join("; ")}`);
console.log("drafts: edits survive a reload on /play and a practice problem; Reset forgets them");
done(0);
