# Release

| | |
|---|---|
| Kind | Process |
| Owner | infra |
| Status | Active |
| Describes | `.github/workflows/edge.yml`, `.github/workflows/publish.yml`, `scripts/edge.py` |

## Install a compiler

Open [GitHub Releases](https://github.com/ryanbai1412/cp-lang/releases)
and choose the newest prerelease tagged `edge-<40-character commit>`.
Download the archive for your platform and `SHA256SUMS` from that release.

| Platform | Archive |
|---|---|
| Linux x64 | `cpl-x86_64-unknown-linux-musl.tar.gz` |
| Linux arm64 | `cpl-aarch64-unknown-linux-musl.tar.gz` |
| macOS Intel | `cpl-x86_64-apple-darwin.tar.gz` |
| macOS Apple silicon | `cpl-aarch64-apple-darwin.tar.gz` |
| Windows x64 | `cpl-x86_64-pc-windows-msvc.zip` |

Compare the archive's SHA-256 with its row in `SHA256SUMS`. Use
`sha256sum <archive>` on Linux, `shasum -a 256 <archive>` on macOS or
`Get-FileHash <archive>` in PowerShell. Extract the archive into a fresh
directory, put it first on PATH and run `cpl --version`. The version ends
in `-edge+` and the first twelve characters of the commit.

Keep the previous directory to roll back. Put it first on PATH again
and verify the version. Editor downloads on the setup page use the
separate channel assets under the historical `edge` tag.

## What ships

Each push to main requests an edge build. Odd and even workflow runs use
separate slots. Each slot finishes its active build and keeps the newest
waiting revision. One publisher handles both slots.

Five targets build in parallel. Apple silicon runners build both macOS targets. An Intel Mac
tests the Intel executable. Each target installs its archive outside
the checkout, checks
the version, type checks two sample programs and runs them against
known answers. Linux jobs also verify static linkage.

After a workflow or packaging change the publisher waits for a build
with matching workflows and packaging rules. It takes the newest
successful main build, verifies the
commit, version and hash of every archive, and uploads the tested files
to a draft. The release includes `latest.json` with the version, commit
and each target's filename, size and SHA-256. After a final check of
the [conformance policy](landing-and-ci.md#after-a-push), it makes the
draft public. Older builds cannot replace a newer published compiler.

To investigate a delay, check the active and pending `edge` runs, then
the `publish` log for the selected revision and conformance result.
The ten-minute target includes queue time.
