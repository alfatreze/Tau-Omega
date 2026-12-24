#!/usr/bin/env bash
# Runs every browser suite against the dev mock, one after another, and prints each suite's last line.
# Usage: cd ui && (npm run dev &) && sleep 4 && bash scripts/run-all.sh      (stop vite afterwards: pkill -f vite)
# A suite that fails prints its error instead of "N checks passed". The workbench suite alone takes about 7 minutes.
cd "$(dirname "$0")/.."
export NODE_PATH=$(npm root -g)
for t in cost-info feedback-logic feedback meter-settings meters-on-pocket cores meter-lab meter-presets workbench marketplace manual disable install-review trim playlist-core playlist-add omega-channel library-footer multi-install saved-list scrollbar game-art theme music-flags activity plugin-match plugin-sections spectrum-library platform-ids card-dest file-types import-review library-vault library-setup-scan library-core-sync m3-packs-wizard offline-intent bit; do
  echo "== $t"; node scripts/$t-test.cjs 2>&1 | tail -1 | cut -c1-120
done
echo ALLDONE
