#!/bin/bash
# Run the same fbdev workload with each renderer on a Cardputer Zero.
set -euo pipefail

probe=$(realpath "${1:?path to the mirui-probe binary}")
stats=/sys/bus/spi/devices/spi0.0/te_stats
shell_unit=gh0st.service
recovery_unit=zeropage-mirui-thaw-$$
[[ -x $probe && -r $stats ]]
pid=$(systemctl --user show "$shell_unit" -p MainPID --value)
[[ $pid =~ ^[1-9][0-9]+$ ]]
read -r uid command < <(ps -p "$pid" -o uid=,comm=)
[[ $uid == "$UID" && $command == gh0st ]]
start=$(awk '{ print $22 }' "/proc/$pid/stat")
[[ $(awk '{ print $3 }' "/proc/$pid/stat") != T ]]
if systemctl --user list-units --type=scope --state=running --no-legend --plain |
    awk '$1 != "init.scope" { active = 1 } END { exit !active }'; then
    echo "Close active apps before measuring the LCD." >&2
    exit 1
fi

thaw() {
    if [[ $(awk '{ print $22 }' "/proc/$pid/stat" 2>/dev/null) == "$start" ]] &&
        kill -CONT "$pid"; then
        systemctl --user stop "$recovery_unit.timer" || true
    fi
}

# Keep recovery in the service manager in case the SSH connection drops.
systemd-run --user --quiet --collect --on-active=45s --unit="$recovery_unit" \
    /bin/bash -c '[[ $(awk "{ print \$22 }" "/proc/$1/stat") == "$2" ]] && kill -CONT "$1"' \
    mirui-recovery "$pid" "$start"
trap thaw EXIT
trap 'exit 130' INT
trap 'exit 143' HUP TERM
kill -STOP "$pid"
for _ in {1..20}; do
    [[ $(awk '{ print $3 }' "/proc/$pid/stat") == T ]] && break
    sleep 0.05
done
[[ $(awk '{ print $3 }' "/proc/$pid/stat") == T ]]

for scene in launcher splash bands; do
    for backend in legacy mirui; do
        echo "before $scene $backend"
        cat "$stats"
        timeout 10s "$probe" "$backend" "$scene" zh-CN 160 --panel
        echo "after $scene $backend"
        cat "$stats"
    done
done
