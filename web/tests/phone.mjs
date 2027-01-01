// Enforces site/R7 (handbook/guidelines/site-checklist.md).
// Phone pass (probe P4, mechanical half): loads each route at 390 px wide and
// lists what sticks out past the viewport, outside any element that scrolls
// sideways on purpose. Run with `pnpm --dir web phone`.
import { base, done, open } from './browser.mjs';
import assert from 'node:assert/strict';

const routes = ['/', '/docs/guides/tour', '/docs/ref/std/algebra', '/learn', '/learn/start', '/learn/intro', '/learn/read/standard-library', '/learn/practice/prime-ranges', '/learn/read/graphs', '/learn/read/dynamic-programming', '/learn/read/greedy-and-two-pointers', '/learn/practice/maze-walk', '/play', '/corpus', '/tools', '/performance', '/setup', '/docs/ref/std/tree', '/errors', '/errors/E0301', '/decisions',
  '/learn/language/ownership-and-mutation',
  '/learn/language/domains-and-index-spaces',
  '/learn/language/optionals',
  '/learn/language/multitest-state',
  '/learn/language/checked-operations',
  '/learn/language/types-widths-proofs',
  '/learn/language/values',
  '/learn/language/standard-library',
  '/learn/language/cpp-and-the-judge',
  '/learn/language/functions-and-closures',
  '/learn/language/sequences-and-views',
  '/learn/language/traits-and-generics',
  '/learn/language/input-and-output',
  '/learn/language/modules-and-prelude',
  '/learn/language/library-powers'];
routes.push('/learn/from/java', '/docs/ref/lib/inventory');
const { page, errors } = await open();
await page.setViewportSize({ width: 390, height: 844 });
let bad = 0;
for (const path of routes) {
  await page.goto(base + path, { waitUntil: 'networkidle' });
  if (path === '/setup') {
    const editors = page.getByRole('tablist', { name: 'Editor' });
    const panel = page.getByRole('tabpanel');
    await editors.getByRole('tab', { name: 'VS Code' }).waitFor();
    for (const tab of await editors.getByRole('tab').all()) {
      await tab.click();
      await page.getByRole('tabpanel', { name: await tab.innerText(), exact: true }).waitFor();
      const button = await tab.boundingBox();
      const content = await panel.boundingBox();
      assert.ok(button.y + button.height <= content.y, `${await tab.innerText()} overlaps its instructions`);
    }
  }
  const found = await page.evaluate(() => {
    const width = document.documentElement.clientWidth;
    const scrolls = (e) => {
      for (let p = e.parentElement; p && p !== document.body; p = p.parentElement) if (/auto|scroll|hidden|clip/.test(getComputedStyle(p).overflowX)) return true;
      return false;
    };
    const out = [];
    for (const e of document.body.querySelectorAll('*')) {
      const r = e.getBoundingClientRect();
      if (r.width && r.right > width + 1 && !scrolls(e) && !out.some((o) => o.node.contains(e))) out.push({ node: e, right: Math.round(r.right) });
    }
    const name = (e) => e.tagName.toLowerCase() + (e.id ? `#${e.id}` : '') + (typeof e.className === 'string' && e.className ? `.${e.className.split(/\s+/).slice(0, 2).join('.')}` : '');
    return { page: document.documentElement.scrollWidth - width, items: out.map((o) => `${name(o.node)} ${o.right}px`) };
  });
  bad += found.page > 0;
  console.log(`phone: ${path} ${found.page > 0 ? `scrolls ${found.page}px sideways` : 'fits'}${found.items.length ? `; past the edge: ${found.items.slice(0, 5).join(', ')}` : ''}`);
}
console.log(`phone: ${routes.length - bad}/${routes.length} routes fit 390 px`);
await page.close();
done(bad || errors.length ? 1 : 0);
