// Enforces site/R7 (handbook/guidelines/site-checklist.md).
// Page weight of the pages a visitor lands on: every response a cold load
// fetches, gzipped at level 9 (the static server here does not compress), and
// the largest contentful paint. Run with `pnpm --dir web page-weight`.
import { gzipSync } from 'node:zlib';
import { base, done, open } from './browser.mjs';

const { page, errors } = await open();
const cdp = await page.context().newCDPSession(page);
// Read through the same session whose buffer we size: the default drops cpl.wasm.
await cdp.send('Network.enable', { maxResourceBufferSize: 64 * 1024 ** 2, maxTotalBufferSize: 128 * 1024 ** 2 });
await cdp.send('Network.setCacheDisabled', { cacheDisabled: true });
for (const [path, budget] of [['/', 800_000], ['/play', null], ['/docs/guides/tour', 900_000]]) {
  const responses = new Map();
  const collect = ({ requestId, response }) => {
    if (response.url.startsWith('http')) responses.set(requestId, response.url);
  };
  cdp.on('Network.responseReceived', collect);
  await page.goto(base + path, { waitUntil: 'networkidle' });
  const lcp = await page.evaluate(
    () =>
      new Promise((done) =>
        new PerformanceObserver((list) => done(Math.round(list.getEntries().at(-1).startTime))).observe({
          type: 'largest-contentful-paint',
          buffered: true,
        }),
      ),
  );
  cdp.off('Network.responseReceived', collect);
  let bytes = 0;
  let compiler = 0;
  for (const [requestId, url] of responses) {
    const { body, base64Encoded } = await cdp.send('Network.getResponseBody', { requestId });
    const size = gzipSync(Buffer.from(body, base64Encoded ? 'base64' : 'utf8'), { level: 9 }).length;
    bytes += size;
    if (new URL(url).pathname.endsWith('.wasm')) compiler += size;
  }
  console.log(
    `page-weight: ${path} ${bytes.toLocaleString('en-US')} bytes gzipped in ${responses.size} requests (${compiler.toLocaleString('en-US')} of it cpl.wasm), LCP ${lcp} ms`,
  );
  if (budget && bytes > budget) throw new Error(`${path} exceeds ${budget} bytes`);
  if ((path === '/play') !== (compiler > 0)) throw new Error(`${path}: unexpected compiler weight ${compiler}`);
}
await page.close();
done(errors.length ? 1 : 0);
