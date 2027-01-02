// One browser page for a smoke test: the chromium run.mjs shares between
// suites (PW_WS), an already running Chrome when CDP is set, otherwise a
// headless Chromium that Playwright starts.

export const base = process.env.BASE ?? 'http://127.0.0.1:3000';

// Compare every painted frame, not just before/after screenshots. LayoutShift
// entries alone miss changes immediately following a keypress or click.
export async function expectStableLayout(page, selectors, action) {
  const probe = await page.evaluateHandle(selectors => {
    const measure = selector => {
      const rect = document.querySelector(selector)?.getBoundingClientRect();
      return rect && [rect.x, rect.y, rect.width, rect.height];
    };
    const before = selectors.map(measure);
    const shifts = new Map();
    let frame;
    function sample() {
      selectors.forEach((selector, i) => {
        const box = measure(selector);
        if (!shifts.has(selector) && (!before[i] || !box || box.some((v, j) => Math.abs(v - before[i][j]) > 1)))
          shifts.set(selector, { before: before[i], during: box ?? 'missing' });
      });
      frame = requestAnimationFrame(sample);
    }
    sample();
    return () => new Promise(resolve => requestAnimationFrame(() => {
      cancelAnimationFrame(frame);
      resolve(Object.fromEntries(shifts));
    }));
  }, selectors);
  let shifts;
  try {
    await action();
  } finally {
    shifts = await probe.evaluate(stop => stop());
    await probe.dispose();
  }
  if (Object.keys(shifts).length) throw Error(`Transient layout shift: ${JSON.stringify(shifts)}`);
}

let current = null;

export async function open() {
  const { chromium } = await import('@playwright/test');
  const browser = process.env.PW_WS
    ? await chromium.connect(process.env.PW_WS)
    : process.env.CDP
      ? await chromium.connectOverCDP(process.env.CDP)
      : await chromium.launch();
  // A connected desktop browser may already have drafts and editor preferences.
  const context = await browser.newContext();
  const page = await context.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  // A draft save changes no DOM, so storage writes wake `until` too.
  await page.addInitScript(() => {
    const set = Storage.prototype.setItem;
    Storage.prototype.setItem = function (...args) {
      set.apply(this, args);
      document.dispatchEvent(new Event('cpl-storage'));
    };
  });
  current = page;
  return { page, errors };
}

/** The last thing a suite does: prints the verdict line run.mjs waits for, then exits. */
export function done(code = 0) {
  console.log(`${RESULT} ${code ? 'fail' : 'pass'}`);
  process.exit(code);
}

export const RESULT = 'suite-result:';

/** The one wait in the browser suites: rechecks `ready` each time the page
 * changes (a DOM mutation, a storage write, a navigation) until it gives
 * something truthy or `ms` pass, and returns its last answer. A check that
 * something does not happen passes `ms` as how long it must stay away. */
export async function until(ready, ms = 10000) {
  const end = Date.now() + ms;
  for (;;) {
    const got = await ready();
    const left = end - Date.now();
    if (got || left <= 0) return got;
    await changed(left);
  }
}

/** Resolves at the page's next change, or after `ms` with none. */
function changed(ms) {
  const navigated = current.waitForEvent('framenavigated', { timeout: ms }).catch(() => {});
  const mutated = current
    .evaluate(
      (ms) =>
        new Promise((wake) => {
          const stop = () => {
            seen.disconnect();
            document.removeEventListener('cpl-storage', stop);
            wake();
          };
          const seen = new MutationObserver(stop);
          seen.observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
          document.addEventListener('cpl-storage', stop);
          AbortSignal.timeout(ms).addEventListener('abort', stop);
        }),
      ms,
    )
    .catch(() => {});
  return Promise.race([navigated, mutated]);
}
