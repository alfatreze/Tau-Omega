#!/usr/bin/env bash
# Runs the browser suites against the dev mock and prints each suite's result. Fails when any suite fails.
# Usage: cd ui && (npm run dev &) && sleep 4 && bash scripts/run-all.sh      (stop vite afterwards: pkill -f vite)
#   run-all.sh            every group, side by side (the workbench suite alone takes about 7 minutes)
#   run-all.sh 2          one group, as CI does
# A new suite goes in one of the groups below; a suite in none of them fails the run.
cd "$(dirname "$0")/.."
export NODE_PATH=$(npm root -g)
GROUPS_OF_SUITES=(
  "workbench"
  "first-run core-saves library-finish cost-info feedback-logic feedback meter-settings meters-on-pocket cores meter-lab meter-presets marketplace disable"
  "manual install-review trim playlist-core playlist-add omega-channel library-footer multi-install saved-list scrollbar game-art theme music-flags activity bit favorites"
  "plugin-match plugin-sections spectrum-library platform-ids card-dest file-types import-review library-vault library-setup-scan library-core-sync m3-packs-wizard offline-intent card-profile marketplace-compare jotego-rename unified-core"
)
for file in scripts/*-test.cjs; do
  name=$(basename "$file" -test.cjs)
  case " ${GROUPS_OF_SUITES[*]} " in *" $name "*) ;; *) echo "FAIL $name is in no group of run-all.sh"; exit 1 ;; esac
done
run_group() {
  local failed=0 out t
  for t in $1; do
    if out=$(node "scripts/$t-test.cjs" 2>&1); then echo "PASS $t: $(tail -1 <<<"$out" | cut -c1-80)"; else echo "FAIL $t"; tail -25 <<<"$out"; failed=1; fi
  done
  return $failed
}
if [ -n "$1" ]; then run_group "${GROUPS_OF_SUITES[$(($1 - 1))]}"; exit; fi
pids=()
for group in "${GROUPS_OF_SUITES[@]}"; do run_group "$group" & pids+=($!); done
failed=0
for pid in "${pids[@]}"; do wait "$pid" || failed=1; done
[ $failed = 0 ] && echo "ALL PASSED" || echo "SOME FAILED"
exit $failed
