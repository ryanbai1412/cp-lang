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

Wait for `dev:play: verified` after the latest change. Next's Ready line
only signals that the editor can open. The preview checks the rendered
picker and served bytes, then exercises Format and Run in worker threads
on each new compiler. To independently check readiness from the repo root:

```bash
set -eo pipefail
base=http://127.0.0.1:3000
page=$(curl -fsS "$base/play/")
grep -Eq 'data-examples="[1-9][0-9]*"' <<<"$page"
curl -fsS "$base/wasm/status.json" | node -e '
  const s = JSON.parse(require("node:fs").readFileSync(0, "utf8"))
  if (!s.build || s.error || s.progress) throw Error(s.error || s.progress || "no build")
'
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

- CSS edits reload live. On restart, expect cached wasm, gen-tools, gen-ref and gate stages.
- Preview generates reference pages, search data and editor hovers. Library
  examples are static and Problems omits compiler verdicts. For Problems
  and the homepage, run from a checkout with the repo's pinned uv available.
- Keep the server and tab open during compiler work. Preview builds in
  `target/preview` alongside regular Cargo builds. On save, watch the terminal
  and the in-page status. A verified compiler replaces the language worker,
  resends the draft for diagnostics and lets an active Run finish.
- A loader edit reuses the WASM. An example edit updates the picker after its
  check. Select the example again to load it without disturbing other drafts.
- **Using previous build** means the visible output is from the last good
  compiler. Expand **Build output**, fix the first error and save. Check for
  a new verified line before trusting results. If Next exits, check the
  terminal for the restart or failure reason. If the supervisor has exited,
  rerun the command and repeat the checks.
- For a 500 after starting Next directly, stop that server and run
  `pnpm dev:play`. Resolve the first failing stage before retrying. Never
  synthesize passing results. Preview reads `web/generated/play-status.json`.
- For full docs and publishing checks use `pnpm --dir web build`. That path
  packages the extension and runs the complete gate in `web/.gate/`.
