#!/bin/sh
# NextUI Tools pak: BrickLive. NextUI exits while a pak runs, so the screen, the
# buttons and the sound card are ours. SELECT+START quits back to NextUI.
D=/mnt/SDCARD/BrickLive
RUN=/tmp/bricklive; mkdir -p "$RUN"
GOV=/sys/devices/system/cpu/cpu0/cpufreq/scaling_governor
old=$(cat "$GOV" 2>/dev/null)
echo performance > "$GOV" 2>/dev/null   # steady clocks for audio
echo 1 > /tmp/stay_awake                 # NextUI: no auto-sleep while it plays
"$D/bin/bricklive" --dir "$D" > "$RUN/bricklive.log" 2>&1
[ -n "$old" ] && echo "$old" > "$GOV" 2>/dev/null
rm -f /tmp/stay_awake
