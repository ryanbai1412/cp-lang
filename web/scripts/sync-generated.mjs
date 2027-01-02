import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';

// Move completed files into the watched tree. Unchanged pages keep their
// timestamps so a compiler edit doesn't reload every open docs page.
export function syncGenerated(staging, destination) {
  const files = new Set(readdirSync(staging, { recursive: true }));
  mkdirSync(destination, { recursive: true });
  for (const file of files) {
    const source = join(staging, file);
    if (statSync(source).isDirectory()) continue;
    const dest = join(destination, file);
    if (existsSync(dest) && readFileSync(dest).equals(readFileSync(source))) continue;
    mkdirSync(dirname(dest), { recursive: true });
    renameSync(source, dest);
  }
  for (const file of readdirSync(destination, { recursive: true })) {
    if (!files.has(file)) rmSync(join(destination, file), { recursive: true, force: true });
  }
  rmSync(staging, { recursive: true, force: true });
}
