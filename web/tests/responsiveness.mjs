// site/R7: a small download can still stop input for seconds during layout or hydration.
import assert from 'node:assert/strict';
import { base, done, open } from './browser.mjs';

const { page, errors } = await open();
const cdp = await page.context().newCDPSession(page);
await cdp.send('Network.enable');
await cdp.send('Network.setCacheDisabled', { cacheDisabled: true });
await page.addInitScript(() => {
  const tasks = [];
  const observer = new PerformanceObserver((list) => tasks.push(...list.getEntries()));
  observer.observe({ type: 'longtask', buffered: true });
  window.blocking = () => [...tasks, ...observer.takeRecords()];
  // Replacing the server-rendered article during hydration loses the
  // browser's fragment target and rebuilds tens of thousands of nodes.
  if (location.hash) {
    const id = decodeURIComponent(location.hash.slice(1));
    const watch = new MutationObserver(() => {
      const target = document.getElementById(id);
      if (!target) return;
      window.initialTarget = target;
      watch.disconnect();
    });
    watch.observe(document, { childList: true, subtree: true });
  }
});
async function measure(path, start = 0) {
  const label = `${page.viewportSize().width}px ${start ? 'search → ' : ''}${path}`;
  const anchor = path.split('#')[1];
  if (anchor) {
    await page.waitForFunction((id) => {
      const heading = document.getElementById(id);
      if (!heading || location.hash !== `#${id}`) return false;
      const { top } = heading.getBoundingClientRect();
      return top >= 0 && top < innerHeight;
    }, anchor, { timeout: 10000 });
    if (anchor === 'first_ge') await page.locator('#first_ge + .reference-entry .cm-content').first().waitFor();
  }
  const { longest, blocking, editors, visible } = await page.evaluate(async ({ since, anchor }) => {
    if (!PerformanceObserver.supportedEntryTypes.includes('longtask')) throw new Error('No long task measurements');
    // Include the commit and first layout after the requested content appears.
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const tasks = window.blocking().filter((t) => t.startTime >= since);
    const rect = anchor && document.getElementById(anchor).getBoundingClientRect();
    return {
      visible: !rect || document.elementFromPoint(rect.left + 1, rect.top + rect.height / 2)?.closest('h3')?.id === anchor,
      longest: Math.max(0, ...tasks.map((t) => t.duration)),
      blocking: tasks.reduce((sum, t) => sum + t.duration - 50, 0),
      editors: document.querySelectorAll('.cm-editor').length,
    };
  }, { since: start, anchor });
  console.log(`responsiveness: ${label}: longest ${longest} ms, blocking ${blocking} ms, ${editors} editors`);
  if (anchor && !start) {
    assert.ok(await page.evaluate((id) => window.initialTarget === document.getElementById(id), anchor),
      `${label} replaced the fragment target during hydration`);
  }
  assert.ok(visible, `${label} heading hidden after layout`);
  assert.ok(editors <= 8, `${label} started too many editors`);
  assert.ok(longest <= 400, `${label} blocked for ${longest} ms in one task`);
  assert.ok(blocking <= 650, `${label} blocked for ${blocking} ms beyond the first 50 ms per task`);
}

const seq = '/docs/ref/std/seq/#first_ge';
for (const width of [1280, 390]) {
  await page.setViewportSize({ width, height: 844 });
  await page.emulateMedia({ colorScheme: width === 390 ? 'dark' : 'light' });
  for (const path of ['/', '/play/', '/learn/', '/learn/practice/bus-seats/', '/docs/guides/tour/', seq, '/docs/ref/std/graph/#dijkstra']) {
    await page.goto(base + path, { waitUntil: 'networkidle' });
    await measure(path);
  }
  await page.goto(base + '/docs/', { waitUntil: 'networkidle' });
  const collapsed = page.locator('#nd-sidebar[data-collapsed="true"]');
  if (width === 1280) {
    await page.keyboard.press('ControlOrMeta+b');
    await collapsed.waitFor({ state: 'attached', timeout: 3000 });
  } else {
    const drawer = page.locator('#nd-sidebar-mobile');
    await page.getByRole('button', { name: 'Open the menu' }).click();
    await drawer.getByRole('link').first().waitFor({ timeout: 3000 });
    await page.keyboard.press('Escape');
    await drawer.waitFor({ state: 'hidden', timeout: 3000 });
  }
  await page.keyboard.press('ControlOrMeta+k');
  const box = page.getByRole('combobox', { name: 'Search' });
  await box.fill('lower_bound');
  await page.locator('[role=option][data-url$="/seq#first_ge"]').first().waitFor();
  const start = await page.evaluate(() => performance.now());
  await box.press('Enter');
  await measure(seq, start);
  if (width === 1280) {
    assert.equal(await collapsed.count(), 1, 'search reset the collapsed sidebar');
    assert.equal(await page.locator('#nd-notebook-layout').getAttribute('data-sidebar-collapsed'), 'true');
    await page.keyboard.press('ControlOrMeta+b');
    await page.locator('#nd-notebook-layout[data-sidebar-collapsed="false"]').waitFor({ timeout: 3000 });
  }
  if (process.env.SEARCH_SHOTS) await page.screenshot({ path: `${process.env.SEARCH_SHOTS}/sequence-${width}.png` });
  assert.equal(await page.locator('.reference-entry :is(h2, h3, h4)').count(), 0, 'headings inside deferred bodies');
  // Keyboard users can reach a preview before the intersection observer fires.
  await page.locator('.reference-entry button').filter({ hasText: 'Edit example:' }).last().focus();
  await page.locator('.reference-entry .cm-content:focus').waitFor({ timeout: 3000 });
}
assert.deepEqual(errors, []);
await page.close();
done(0);
