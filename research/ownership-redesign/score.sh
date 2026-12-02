#!/usr/bin/env bash
# Runs every corpus case through cpl-driver; prints expect vs got.
bin=${CPL_NEXT:-target/debug/cpl-dev}
for f in research/ownership-redesign/corpus/*.cp; do
  exp=$(sed -n 's#^// expect: ##p' "$f" | head -1)
  out=$(timeout 30 "$bin" "$f" 2>&1 | head -3)
  code=$(grep -oE "E0[0-9]{3}" <<<"$out" | head -1)
  if [[ -n $code ]]; then got="error $code"; else got=ok; fi
  mark=PASS; [[ $exp == ok && $got != ok ]] && mark=FALSE-POS
  [[ $exp == error* && $got == ok ]] && mark=MISS
  [[ $exp == error* && $got == error* && $exp != "$got" ]] && mark=WRONG-CODE
  printf '%-10s %-48s %-12s %s\n' "$mark" "$(basename "$f" .cp)" "$exp" "$(head -1 <<<"$out" | cut -c1-110)"
done
