#!/bin/bash
# The legacy public key verifies Store catalogs only. ZeroPage has no
# configured system feed, and the Debian sources come from the base tree.
set -euo pipefail
dest=$1
repo=$SRC/os/repo
if [ -f "$repo/gh0st-archive-keyring.pgp" ]; then
    install -D -m 644 "$repo/gh0st-archive-keyring.pgp" \
        "$dest/usr/share/keyrings/gh0st-archive-keyring.pgp"
fi

# Keep the selected Raspberry Pi firmware and camera stack together until
# ZeroPage ships its own tested replacements. Other Debian packages update.
policy="$dest/etc/apt/preferences.d/zeropage-upstream.pref"
install -d "$(dirname "$policy")"
cat > "$policy" <<'EOF'
Package: *
Pin: origin "therezor.github.io"
Pin-Priority: -1

Package: *
Pin: release o=Gh0st
Pin-Priority: -1
EOF
rpt=$(jq -r '[.rpt[] | select(.use == "image" or .use == "repo") | .name] | join(" ")' "$OS/lock.json")
printf '\nPackage: %s\nPin: release o=Debian\nPin-Priority: -1\n' "$rpt" >> "$policy"
