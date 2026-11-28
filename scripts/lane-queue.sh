#!/usr/bin/env bash
# lane-j-check's landing queue: the one runner that pushes to lane-j-check (coordinator 04:34).
#
#   scripts/lane-queue.sh [--once]
#
# A lane hands in work with `git push origin <sha>:refs/heads/queue/<lane>-<name>` (a branch
# push runs only the cheap checks). Like a merge queue, each pass cherry-picks every waiting
# branch's commits not yet on lane-j-check onto its tip, in queue order, and gates the combined
# tip once through the pre-push hook (build, clippy on touched crates, lane tests, the
# shrink-only ratchet); on green it pushes and deletes every branch in the batch (coordinator
# 13:00 11-28). A red batch is halved and each half gated, down to the one branch that fails;
# a branch that doesn't cherry-pick leaves the batch alone. A rejected branch stays, its reason
# in target/lane-queue/<branch>.log, and is taken again once its head moves. A branch whose
# commits another waiting branch already holds is not gated on its own; it goes with that one.
set -uo pipefail
cd "$(git rev-parse --show-toplevel)" || exit 1
mkdir -p target/lane-queue
log() { echo "lane-queue $(date -u +%H:%M:%S) $*" | tee -a target/lane-queue/queue.log; }
once=0
# A failure before the gates that is not a conflict (no log, a git error) is the runner's, not
# the branch's: 3 branches in a row failing with the same one stop the runner, rather than
# rejecting every branch for hours as when target/lane-queue was deleted (coordinator 12:33 11-28).
streak=0 last=
unhealthy() {  # $1 = the failure's first line; empty for a real conflict
    if [ -z "$1" ]; then streak=0; return; fi
    if [ "$1" = "$last" ]; then streak=$((streak + 1)); else streak=1 last=$1; fi
    if [ "$streak" -ge 3 ]; then
        log "queue-health: $streak branches in a row failed before the gates with: $1; stopping"
        exit 2
    fi
}
[ "${1:-}" = --once ] && once=1

key() { echo "target/lane-queue/${1//\//-}.log"; }

# True when $1's commits cherry-pick onto lane-j-check alone; leaves HEAD where it was.
picks() {
    local at ok=1
    at=$(git rev-parse HEAD)
    git checkout -q --detach origin/lane-j-check &&
        git cherry-pick --empty=drop $(git rev-list --reverse --no-merges "origin/lane-j-check..$1") >/dev/null 2>&1 && ok=0
    [ $ok = 0 ] || git diff --name-only --diff-filter=U >target/lane-queue/picks.files 2>/dev/null
    git cherry-pick --abort >/dev/null 2>&1
    git checkout -q --force --detach "$at"
    return $ok
}

# Records that $1 at $2 no longer applies to lane-j-check, once per head: its .head parks it
# until the owner moves it, and target/lane-queue/conflicts.tsv (time, branch, head, lane tip,
# conflicted files) is what the owner is told from; $CPL_QUEUE_NOTIFY, a program, gets the row.
conflict() {  # $1 = branch, $2 = head, $3 = the conflicted files, one per line
    [ "$(cat "$(key "$1").head" 2>/dev/null)" = "$2" ] && return 0
    echo "$2" >"$(key "$1").head"
    local row
    row="$(date -u +%FT%TZ)	$1	$2	$(git rev-parse origin/lane-j-check)	$(printf '%s' "$3" | paste -sd, -)"
    printf '%s\n' "$row" >>target/lane-queue/conflicts.tsv
    log "$1 ($2): doesn't cherry-pick onto lane-j-check $(git rev-parse --short origin/lane-j-check); conflicts in ${3//$'\n'/ }"
    [ -n "${CPL_QUEUE_NOTIFY:-}" ] && "$CPL_QUEUE_NOTIFY" "$row" >>target/lane-queue/queue.log 2>&1
    return 0
}

# After lane-j-check moves, every waiting branch that stops applying to it is reported now,
# not when its batch comes up (coordinator 13:58 11-28).
eager() {
    git fetch -q origin lane-j-check '+refs/heads/queue/*:refs/remotes/origin/queue/*' || return 0
    local b h
    for b in $(git for-each-ref --format='%(refname:lstrip=3)' refs/remotes/origin/queue/); do
        h=$(git rev-parse "origin/$b")
        [ "$(cat "$(key "$b").head" 2>/dev/null)" = "$h" ] && continue
        [ -z "$(git cherry origin/lane-j-check "$h" | grep '^+')" ] && continue
        picks "$h" || conflict "$b" "$h" "$(cat target/lane-queue/picks.files 2>/dev/null)"
    done
}

# Cherry-picks each branch's commits onto lane-j-check in turn; BUILT gets the branches that
# brought commits, TIP each one's tip in the batch.
declare -A TIP
build() {
    BUILT=()
    # A gate or cherry-pick stopped partway leaves the tree dirty, and then no checkout works.
    if ! git checkout -q --detach origin/lane-j-check 2>>target/lane-queue/queue.log; then
        log "the runner's tree was dirty; forcing it back to lane-j-check"
        git cherry-pick --abort >/dev/null 2>&1
        if ! git checkout -q --force --detach origin/lane-j-check || ! git clean -fdxq -e target/; then
            unhealthy "checkout of lane-j-check fails; see queue.log"
            return 1
        fi
    fi
    local b head out before files
    for b in "$@"; do
        out=$(key "$b") head=$(git rev-parse "origin/$b") before=$(git rev-parse HEAD)
        if ! git cherry-pick --empty=drop $(git rev-list --reverse --no-merges "origin/lane-j-check..$head") >"$out" 2>&1; then
            files=$(git diff --name-only --diff-filter=U 2>/dev/null)
            git cherry-pick --abort >/dev/null 2>&1
            git reset -q --hard "$before"
            # One that conflicts only with the batch before it waits for the batch, not for its owner.
            if [ ${#BUILT[@]} -gt 0 ] && picks "$head"; then
                log "$b ($head): conflicts with the batch before it, not with lane-j-check; taken again next pass"
                continue
            fi
            if grep -q CONFLICT "$out" 2>/dev/null; then
                conflict "$b" "$head" "$files"
            else
                echo "$head" >"$out.head"
                log "$b ($head): doesn't cherry-pick onto lane-j-check; see $out"
            fi
            unhealthy "$(grep -q CONFLICT "$out" 2>/dev/null || grep -m1 -E 'error|fatal' "$out" 2>/dev/null || echo "no log written to $out")"
            continue
        fi
        streak=0
        [ "$(git rev-parse HEAD)" = "$before" ] && continue  # an earlier branch in the batch holds its commits
        TIP[$b]=$(git rev-parse HEAD)
        BUILT+=("$b")
    done
}

# Each landed branch's ratchet on its own, from the tip before it in the batch: a rise one
# branch hides behind another's fall is named in that branch's log, though the gate was one run.
attribute() {  # $1 = the lane tip the batch went onto; then the landed branches in order
    local prev=$1 b got
    shift
    for b in "$@"; do
        git checkout -q --force --detach "${TIP[$b]}" || return 0
        got=$(CPL_RATCHET_BASE=$prev CPL_RATCHET_LANE=$prev uv run --quiet python scripts/debt-ratchet.py --check 2>&1)
        printf '%s\n' "$got" >>"$(key "$b")"
        grep -q ERROR <<<"$got" &&
            log "$b: on its own, from $prev, the ratchet has $(grep -c ERROR <<<"$got") ERROR line(s); see $(key "$b")"
        prev=${TIP[$b]}
    done
}

batch() {  # $@ = branches in queue order
    [ $# -gt 0 ] || return 0
    git fetch -q origin lane-j-check || return 1
    build "$@" || return 1
    [ ${#BUILT[@]} -gt 0 ] || return 0
    set -- "${BUILT[@]}"
    local base tip g=target/lane-queue/gate.log t0=$SECONDS b
    base=$(git rev-parse origin/lane-j-check) tip=$(git rev-parse HEAD)
    log "gating $tip: $*"
    if CPL_LANE_QUEUE=1 git push origin HEAD:lane-j-check >"$g" 2>&1; then
        for b in "$@"; do
            git push -q origin --delete "$b" >/dev/null 2>&1
            rm -f "$(key "$b").head"
        done
        log "pushed as $tip in $((SECONDS - t0)) s: $*"
        attribute "$base" "$@"
        eager
        return 0
    fi
    if grep -q "cannot lock ref\|non-fast-forward\|fetch first" "$g"; then
        log "lane-j-check moved during the gates; taking the batch again"
        return 0
    fi
    if [ $# -eq 1 ]; then
        cat "$g" >>"$(key "$1")"
        git rev-parse "origin/$1" >"$(key "$1").head"
        log "$1 ($(git rev-parse "origin/$1")): a gate failed; see $(key "$1")"
        return 0
    fi
    local half=$((($# + 1) / 2))
    cp "$g" "target/lane-queue/gate-${tip:0:9}.log"
    log "the batch of $# failed a gate (target/lane-queue/gate-${tip:0:9}.log); gating its first $half and then the rest"
    batch "${@:1:half}"
    batch "${@:half+1}"
}

# True when another waiting branch's commits include all of $1's ($2.. = the waiting branches);
# of two with the same head, the first stands for both.
contained() {
    local b=$1 h t th seen=0
    h=$(git rev-parse "origin/$b")
    shift
    for t in "$@"; do
        [ "$t" = "$b" ] && { seen=1; continue; }
        th=$(git rev-parse "origin/$t")
        if [ "$th" = "$h" ]; then
            [ $seen = 0 ] && return 0
            continue
        fi
        git merge-base --is-ancestor "$h" "$th" && return 0
        [ -z "$(git cherry "$th" "$h" origin/lane-j-check | grep '^+')" ] && return 0
    done
    return 1
}

factory() { git diff --quiet "origin/lane-j-check...origin/$1" -- . ':!scripts'; }

while :; do
    mkdir -p target/lane-queue
    git fetch -q --prune origin lane-j-check '+refs/heads/queue/*:refs/remotes/origin/queue/*'
    # Below 5 GB free the gates fail for want of disk, not of a branch (D lost 40 min to it).
    if [ "$(df --output=avail -k . | tail -1)" -lt 5000000 ]; then
        [ "${low:-0}" = 1 ] || log "under 5 GB free; waiting for disk before the next gate"
        low=1; sleep 30; continue
    fi
    low=0
    all=$(git for-each-ref --sort=committerdate --format='%(refname:lstrip=3)' refs/remotes/origin/queue/)
    # A branch that changes only scripts/ (the queue's own tools) goes first: it gates in
    # minutes and can unblock every branch behind it.
    branches=$(for b in $all; do factory "$b" && echo "$b"; done; for b in $all; do factory "$b" || echo "$b"; done)
    ready=()
    for b in $branches; do
        h=$(git rev-parse "origin/$b")
        [ "$(cat "$(key "$b").head" 2>/dev/null)" = "$h" ] && continue  # rejected before, unchanged
        if [ -z "$(git cherry origin/lane-j-check "$h" | grep '^+')" ]; then
            git push -q origin --delete "$b" >/dev/null 2>&1
            log "$b ($h): already on lane-j-check"
            continue
        fi
        ready+=("$b")
    done
    tips=()
    for b in "${ready[@]}"; do contained "$b" "${ready[@]}" || tips+=("$b"); done
    batch "${tips[@]}"
    [ "$once" = 1 ] && exit 0
    sleep 30
done
