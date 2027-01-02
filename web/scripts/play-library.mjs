// Run the same passkey and sync handlers as the Worker. Only the private
// object store differs. Preview storage lives for the server process.
import { library } from '../worker/library.ts';

const objects = new Map();
const bucket = {
  async get(key) { return objects.get(key) ?? null; },
  async put(key, data, { onlyIf } = {}) {
    const prior = objects.get(key);
    if (onlyIf?.etagDoesNotMatch === '*' && prior) return null;
    if (onlyIf?.etagMatches && prior?.etag !== onlyIf.etagMatches) return null;
    const object = { etag: crypto.randomUUID(), text: async () => data };
    objects.set(key, object);
    return object;
  },
  async delete(key) { objects.delete(key); },
};

export async function playLibrary(req, res) {
  try {
    const host = req.headers['x-forwarded-host'] ?? req.headers.host;
    const protocol = req.headers['x-forwarded-proto'] ?? 'http';
    const request = new Request(protocol + '://' + host + req.url, {
      method: req.method, headers: req.headers, body: req.method === 'GET' ? undefined : req, duplex: 'half',
    });
    const response = await library(request, bucket);
    res.writeHead(response.status, Object.fromEntries(response.headers));
    res.end(Buffer.from(await response.arrayBuffer()));
  } catch {
    res.writeHead(500).end();
  }
}
