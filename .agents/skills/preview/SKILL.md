---
name: preview
description: Start, refresh, verify and share a local CP Lang website preview for the playground (/play/) with the matching browser compiler. Use for playground UI changes, local demos and preview startup errors.
---

# Preview the CP Lang playground

From the repository root, start `pnpm dev:play` in a dedicated background
shell. Keep the server alive for the user. The default port is 3000.
Set `PORT` to override it and adjust the checks below.
On a fresh machine follow README Setup through `pnpm install`. With the
pinned Rust toolchain and `wasm32-unknown-unknown`, preview works offline.

## Verify before sharing

Next can report Ready even when the first render fails. From the repo root
check the page and compare every served compiler file with the build:

```bash
set -eo pipefail
base=http://127.0.0.1:3000
page=$(curl -fsS "$base/play/")
grep -q 'Load an example' <<<"$page"
for file in cpl.js cpl.worker.js cpl.wasm; do
  curl -fsS "$base/wasm/$file" | cmp - "dist/wasm/$file"
done
```

For a browser smoke check, open **Load an example**, choose **No sentinels**,
insert extra spaces between the first `let` and `n`, and click **Format**.
Expect `let n` again. **Run** with the supplied input should print `4`.

Share through Devin's browser preview on port 3000 with path `/play/`.
This workflow needs no deployment or CI run.

## Refresh and recover

- CSS edits reload live. On restart, expect cached wasm, gen-tools and gate stages.
- Compiler, std and example edits trigger a rebuild and Next restart. After it
  finishes, reload the tab and verify again. A failed rebuild waits for the next
  edit. A failed initial build exits, so rerun the command after fixing it.
- For a 500 after starting Next directly, stop that server and run
  `pnpm dev:play`. Resolve the first failing stage before retrying. Never
  synthesize passing results. Preview reads `web/generated/play-status.json`.
- For full docs and publishing checks use `pnpm --dir web build`. That path
  packages the extension and runs the complete gate in `web/.gate/`.
