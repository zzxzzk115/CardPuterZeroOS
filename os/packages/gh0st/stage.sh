#!/bin/bash
# Installs the release binaries from the workspace build (step debs) and the
# files in packaging/, which scripts/deploy.sh installs the same way.
set -euo pipefail
dest=$1
out=$CARGO_TARGET_DIR/aarch64-unknown-linux-musl/release
pk=$SRC/packaging
install -D -m 644 -t "$dest/usr/share/fonts/opentype/gh0st" \
    "$SRC/assets/fonts/NotoSansSC-Regular.otf" "$SRC/assets/fonts/NotoSansSC-OFL.txt"
install -D -m 644 -t "$dest/usr/share/fonts/truetype/gh0st" \
    "$SRC/assets/fonts/ark-pixel-12px-monospaced-zh_hans.ttf" "$SRC/assets/fonts/ArkPixel-OFL.txt" \
    "$SRC/assets/fonts/ZLabsRoundPix_16px_MS_CN.ttf" "$SRC/assets/fonts/ZLabsRoundPix-16-OFL.txt"
install -D -m 644 -t "$dest/usr/share/gh0st/ime" \
    "$SRC/assets/ime/pinyin.tsv" "$SRC/assets/ime/pinyin-initials.tsv" \
    "$SRC/assets/ime/LICENSE" "$SRC/assets/ime/AUTHORS"
install -D -m 755 "$out/gh0st" "$dest/usr/bin/gh0st"
install -m 755 "$out/gh0st-settings" "$dest/usr/bin/gh0st-settings"
install -D -m 644 "$pk/systemd/fb_load.service.d/gh0st.conf" \
    "$dest/usr/lib/systemd/system/fb_load.service.d/gh0st.conf"
install -m 644 -t "$dest/usr/lib/systemd/system" "$pk"/systemd/splash/*.service
install -D -m 644 "$pk/systemd/splash/gh0st-panel.tmpfiles" "$dest/usr/lib/tmpfiles.d/gh0st-panel.conf"
for action in halt poweroff; do
    wants="$dest/usr/lib/systemd/system/$action.target.wants"
    install -d "$wants"
    ln -s ../gh0st-shutdown-splash@.service "$wants/gh0st-shutdown-splash@shutdown.service"
done
wants="$dest/usr/lib/systemd/system/reboot.target.wants"
install -d "$wants"
ln -s ../gh0st-shutdown-splash@.service "$wants/gh0st-shutdown-splash@restart.service"
install -m 755 "$out/gh0st-update" "$dest/usr/bin/gh0st-update"
install -m 755 "$out/gh0st-store" "$dest/usr/bin/gh0st-store"
install -m 755 "$out/gh0st-keyring" "$dest/usr/bin/gh0st-keyring"
install -m 755 "$out/gh0st-files" "$dest/usr/bin/gh0st-files"
install -m 755 "$out/gh0st-text" "$dest/usr/bin/gh0st-text"
# Tools that call xdg-open get gh0st open (preinst diverts xdg-utils').
ln -s gh0st "$dest/usr/bin/xdg-open"
install -m 755 "$out/gh0st-keyboard" "$dest/usr/bin/gh0st-keyboard"
ln -s gh0st "$dest/usr/bin/gh0st-shell"
# pkexec runs the helper by this path. A hard link: the same root-owned file,
# not a symlink, which pkexec refuses.
install -d "$dest/usr/libexec"
ln "$dest/usr/bin/gh0st" "$dest/usr/libexec/gh0st-helper"
# sudo runs this for an app that asks for root. A hard link, so the shell
# knows its own binary asks (docs/isolation.md, Root apps).
ln "$dest/usr/bin/gh0st" "$dest/usr/libexec/gh0st-askpass"
ln "$dest/usr/bin/gh0st" "$dest/usr/libexec/gh0st-root-request"
install -D -m 755 "$pk/sudo/sudo" "$dest/usr/lib/gh0st/sudo/sudo"
# sudo's PAM stack runs this before the password: an app the user allowed
# root goes through without it. Root's alone, as pam_exec runs it.
ln "$dest/usr/bin/gh0st" "$dest/usr/libexec/gh0st-root-check"
install -D -m 644 "$pk/pam/gh0st-root-apps" "$dest/usr/share/pam-configs/gh0st-root-apps"
install -D -m 440 "$pk/sudoers/gh0st-root-apps" "$dest/etc/sudoers.d/gh0st-root-apps"
install -D -m 644 -t "$dest/usr/share/gh0st/applications" \
    "$pk/applications/settings.desktop" "$pk/applications/store.desktop" \
    "$pk/applications/update.desktop" "$pk/applications/keyring.desktop" \
    "$pk/applications/files.desktop" "$pk/applications/text.desktop" \
    "$pk/applications/keyboard.desktop"
install -D -m 644 "$pk/polkit/50-gh0st.rules" "$dest/usr/share/polkit-1/rules.d/50-gh0st.rules"
install -D -m 644 "$pk/polkit/org.gh0st.policy" \
    "$dest/usr/share/polkit-1/actions/org.gh0st.policy"
install -d "$dest/usr/share/APPLaunch/applications"
# Example colour schemes, listed after the built-ins (docs/design.md).
install -D -m 644 -t "$dest/usr/share/gh0st/palettes" "$pk"/palettes/*.palette
# The update engine: its units, folders and network trigger (docs/updates.md).
up=$pk/systemd/update
install -D -m 644 -t "$dest/usr/lib/systemd/system" \
    "$up/gh0st-update-check.service" "$up/gh0st-update-daily.service" \
    "$up/gh0st-update-daily.timer" "$up/gh0st-update-install.service" \
    "$up/gh0st-update-autoremove.service"
install -D -m 644 "$up/gh0st-update.tmpfiles" "$dest/usr/lib/tmpfiles.d/gh0st-update.conf"
install -D -m 755 "$up/90-gh0st-update" "$dest/usr/lib/NetworkManager/dispatcher.d/90-gh0st-update"
# The Store's engine: its unit and folders (docs/store.md).
st=$pk/systemd/store
install -m 644 -t "$dest/usr/lib/systemd/system" "$st/gh0st-store.service"
install -D -m 644 "$st/gh0st-store.tmpfiles" "$dest/usr/lib/tmpfiles.d/gh0st-store.conf"
# The keyring's vault folder (docs/keyring.md).
install -D -m 644 "$pk/systemd/keyring/gh0st-keyring.tmpfiles" \
    "$dest/usr/lib/tmpfiles.d/gh0st-keyring.conf"
# The same entry under freedesktop's folder, as gh0st-<name>.desktop: the
# id gio and xdg-mime write into mimeapps.list (docs/apps.md).
install -d "$dest/usr/share/applications"
for f in "$dest"/usr/share/gh0st/applications/*.desktop; do
    n=$(basename "$f")
    ln -s "../gh0st/applications/$n" "$dest/usr/share/applications/gh0st-$n"
done
