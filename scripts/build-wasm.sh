#!/usr/bin/env bash
# Builds the site's language server: crates/cpl-wasm as cpl.wasm, with the JavaScript that
# loads it, into dist/wasm/ (not tracked). plan/next/design/editor/web.md 3, decision 792.
#
#   scripts/build-wasm.sh            build into dist/wasm/
#   scripts/build-wasm.sh --out DIR  build into DIR
#   scripts/build-wasm.sh --names DIR  cpl.wasm only, keeping function names, into DIR
#                                    (web/scripts/wasm-size.mjs reads which crate each byte is from)
#   scripts/build-wasm.sh --source   print the key of the sources a build is made from
#                                    (<out>/source.txt holds it)
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# Hash the files Cargo reads, including new and unstaged inputs. Committing
# the same bytes during a build must not change the key.
source_key() (
    cd "$root"
    local paths=(crates std spec Cargo.toml Cargo.lock .cargo rust-toolchain.toml scripts/build-wasm.sh)
    { printf '%s\n' "${CPL_CHANNEL-dev}" "${CPL_COMMIT-}"
      find "${paths[@]}" -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum
    } | sha256sum | cut -c1-16
)

out="$root/dist/wasm"
names=false
while [ $# -gt 0 ]; do
    case "$1" in
        --source) source_key; exit 0 ;;
        --out) out="$(realpath -m "${2:?--out needs a directory}")"; shift ;;
        --names) names=true; out="$(realpath -m "${2:?--names needs a directory}")"; shift ;;
        -h | --help) sed -n '2,10s/^# \{0,1\}//p' "$0"; exit 0 ;;
        *) echo "build-wasm: unknown argument \`$1\`" >&2; exit 2 ;;
    esac
    shift
done

target=wasm32-unknown-unknown
cd "$root"
if ! rustc --print target-libdir --target "$target" 2>/dev/null | xargs test -d; then
    # Into the toolchain that builds: a plain add can go to rustup's default instead.
    rustup target add --toolchain "$(basename "$(rustc --print sysroot)")" "$target" >&2
fi
if $names; then
    # Its own target dir, so the shipped build is not relinked.
    export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}/wasm-names"
    cargo build -q -p cpl-wasm --target "$target" --profile wasm --config 'profile.wasm.strip=false'
    mkdir -p "$out"
    cp "$CARGO_TARGET_DIR/$target/wasm/cpl_wasm.wasm" "$out/cpl.wasm"
    exit 0
fi
key=$(source_key)
cargo build -q -p cpl-wasm --target "$target" --profile wasm
dir="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')"
mkdir -p "$out"
rm -f "$out/source.txt"
cp "$dir/$target/wasm/cpl_wasm.wasm" "$out/cpl.wasm"
cp crates/cpl-wasm/js/cpl.js crates/cpl-wasm/js/cpl.worker.js "$out/"
if [[ "$(source_key)" != "$key" ]]; then
    echo "build-wasm: inputs changed during compilation, rerun the build" >&2
    exit 1
fi
printf '%s\n' "$key" > "$out/source.txt"
echo "build-wasm: $out/cpl.wasm: $(stat -c %s "$out/cpl.wasm") bytes, $(gzip -9c "$out/cpl.wasm" | wc -c) gzip" >&2
