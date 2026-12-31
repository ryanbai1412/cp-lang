import { searchClient } from './search-client';

const client = searchClient();
void client.open().catch(() => {}); // Retry on the first query if preloading fails.

self.onmessage = async ({ data, ports }: MessageEvent<string>) => {
  const [reply] = ports;
  try {
    reply.postMessage(await client.search(data));
  } catch {
    reply.postMessage(null);
  } finally {
    reply.close();
  }
};
