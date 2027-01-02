# A background git status can briefly lock the index, even after a long
# check. Wait for its writer, then read the tree again, never a saved hash.
write_tree() {
    local tree lock attempt
    if tree=$(git write-tree 2>/dev/null); then
        printf '%s\n' "$tree"
        return
    fi
    lock=$(git rev-parse --git-path index).lock || return 1
    for ((attempt = 0; attempt < 20; attempt++)); do
        [[ -e "$lock" ]] || break
        sleep 0.1
    done
    git write-tree
}
