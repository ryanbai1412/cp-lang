#!/usr/bin/env bash
# Run by a job before it stamps target/.ci-sha with HEAD (after scripts/ci-mtime.sh): the stamp
# claims every unit in target/ is current at HEAD, but a job builds only some
# profiles and feature sets. A unit of a crate changed since the restored base
# that this job didn't rebuild is stale, and back-dated sources would make
# cargo trust it next run (PR #13 and #16 built cpl-next-check against a
# pre-Interactor cpl-diag). Its fingerprint goes, so cargo rebuilds it.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f target/.ci-restored ] && [ -f target/.ci-start ] || exit 0
restored=$(cat target/.ci-restored)
git cat-file -e "$restored^{commit}" 2>/dev/null || { echo "ci-prune-target: $restored is gone; pruning every fingerprint this job didn't write"; restored=; }
if [ -n "$restored" ]; then
    crates=$(git diff --name-only "$restored" HEAD -- crates | cut -d/ -f2 | sort -u)
else
    crates=$(git ls-files crates | cut -d/ -f2 | sort -u)
fi
n=0
for c in $crates; do
    lib=${c//-/_}
    while IFS= read -r -d '' fp; do
        rm -rf "$fp"
        n=$((n + 1))
    done < <(find target -mindepth 3 -maxdepth 3 -path '*/.fingerprint/*' \( -name "$c-*" -o -name "$lib-*" \) ! -newer target/.ci-start -print0)
done
echo "ci-prune-target: pruned $n stale fingerprint(s) of crates changed since ${restored:0:9}"
