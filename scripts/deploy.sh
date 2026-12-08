#!/usr/bin/env bash
# Mac side: download the latest successful CI build and push it to the Brick over adb.
#   scripts/deploy.sh            latest successful run of "build" on main
#   scripts/deploy.sh <run-id>   a specific run
# Your scores in BrickLive/scores/ are never overwritten (examples are copied there
# only when missing, by bricklive itself).
set -euo pipefail
REPO=${REPO:-reverbrick/bricklive}
DEST=${DEST:-/mnt/SDCARD/BrickLive}
RUN_ID=${1:-$(gh run list -R "$REPO" -w build -b main -s success -L 1 --json databaseId -q '.[0].databaseId')}
[ -n "$RUN_ID" ] || { echo "no successful build run found" >&2; exit 1; }

TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
echo "downloading run $RUN_ID"
gh run download "$RUN_ID" -R "$REPO" -n BrickLive -D "$TMP"

adb get-state >/dev/null
adb shell "killall bricklive 2>/dev/null; mkdir -p '$DEST'"
adb push "$TMP/BrickLive/." "$DEST/" | tail -1
PAK=/mnt/SDCARD/Tools/tg5040/BrickLive.pak
adb shell "chmod +x '$DEST'/bin/* '$DEST/BrickLive.pak/launch.sh'; mkdir -p '$PAK' && cp '$DEST/BrickLive.pak/launch.sh' '$PAK/' && chmod +x '$PAK/launch.sh'; cat '$DEST/VERSION.txt'"
echo "deployed to $DEST: open Tools -> BrickLive on the Brick"
