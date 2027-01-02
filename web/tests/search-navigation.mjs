import assert from 'node:assert/strict';
import { base, done, open } from './browser.mjs';

const { page, errors } = await open();
const box = page.getByRole('combobox', { name: 'Search' });
const list = page.getByRole('listbox');
const rows = list.getByRole('option');

async function visible(index) {
  await page.waitForFunction(i => {
    const list = document.querySelector('[role=listbox]');
    const row = list?.querySelectorAll('[role=option]').item(i);
    if (row?.ariaSelected !== 'true') return false;
    const bounds = list.getBoundingClientRect();
    const rect = row.getBoundingClientRect();
    return rect.top >= Math.max(0, bounds.top) - 1 &&
      rect.bottom <= Math.min(innerHeight, bounds.bottom) + 1;
  }, index, { timeout: 3000 }).catch(async error => {
    console.error(await list.evaluate((el, i) => ({
      index: i, active: el.querySelector('[aria-selected=true]')?.dataset.url,
      list: el.getBoundingClientRect(), row: el.querySelectorAll('[role=option]')[i]?.getBoundingClientRect(),
      scroll: el.scrollTop,
    }), index));
    throw error;
  });
}

async function navigate(width, height, key) {
  await page.setViewportSize({ width, height });
  await page.keyboard.press(key);
  await box.fill('map');
  await rows.first().and(page.locator('[data-url$="/seq#map"]')).waitFor();
  await visible(0);
  const last = await rows.count() - 1;
  assert.ok(await list.evaluate(el => el.scrollHeight > el.clientHeight));
  await box.press('ArrowUp');
  await visible(last);
  await box.press('ArrowDown');
  await visible(0);
  await list.hover();
  await page.mouse.wheel(0, 160);
  await page.waitForFunction(() => document.querySelector('[role=listbox]').scrollTop > 0);
  await box.fill('dijkstra');
  await rows.first().and(page.locator('[data-url$="/graph#dijkstra"]')).waitFor();
  await visible(0);
  await box.press('Escape');
  await box.waitFor({ state: 'hidden' });
}

// The home and notebook layouts must anchor the same navigation at both edges.
async function headerBounds(path) {
  await page.goto(base + path, { waitUntil: 'networkidle' });
  const bounds = [];
  for (const width of [390, 1440, 1920]) {
    await page.setViewportSize({ width, height: 800 });
    await page.evaluate(() => document.fonts.ready);
    // A spanning header can enlarge the outer grid tracks at the article's expense.
    if (path !== '/') {
      const { columns, rowWidth } = await page.locator('#nd-notebook-layout').evaluate(grid => {
        const tracks = getComputedStyle(grid).gridTemplateColumns.split(' ').map(parseFloat);
        return {
          columns: Math.round(tracks[1] + tracks[2] + tracks[3]),
          rowWidth: grid.querySelector('#nd-subnav').firstElementChild.offsetWidth,
        };
      });
      assert.equal(columns, rowWidth, `${path} content width at ${width}px`);
    }
    bounds.push(await page.locator('#nd-nav, #nd-subnav').evaluate(header => {
      const row = header.firstElementChild;
      return [header.offsetWidth, header.offsetHeight, row.firstElementChild.getBoundingClientRect().left,
        row.getBoundingClientRect().right];
    }));
  }
  return bounds;
}

const home = await headerBounds('/');
assert.deepEqual(await headerBounds('/learn/'), home);
assert.deepEqual(await headerBounds('/docs/guides/tour/'), home);
await navigate(1280, 800, 'Meta+k');
await navigate(390, 460, 'Control+k');
await navigate(900, 400, 'Meta+k');
assert.deepEqual(errors, []);
done(0);
