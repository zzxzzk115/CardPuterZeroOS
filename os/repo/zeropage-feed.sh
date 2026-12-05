#!/bin/bash
# Build a signed snapshot and its device configuration without uploading it.
# Usage: zeropage-feed.sh SUITE OUT HTTPS_URI KEY_FINGERPRINT DEBDIR...
set -euo pipefail

suite=${1:?stable or edge}
out=${2:?output directory}
uri=${3:?HTTPS repository URI}
signer=${4:?ZeroPage archive key fingerprint}
shift 4

die() { printf 'error: %s\n' "$*" >&2; exit 1; }
case $suite in stable|edge) ;; *) die "unknown suite $suite" ;; esac
[[ $uri =~ ^https://[A-Za-z0-9][A-Za-z0-9.:-]*(/[A-Za-z0-9_./%~-]*)?$ ]] ||
    die "use a single HTTPS repository URI"
host=${uri#https://}
host=${host%%/*}
host=${host%%:*}
[[ ${host,,} != therezor.github.io && ${host,,} != therezor.github.io. ]] ||
    die "use a ZeroPage repository URI"
[[ $signer =~ ^[[:xdigit:]]{40}$ ]] || die "use the full primary-key fingerprint"
signer=${signer^^}
[[ $# -gt 0 ]] || die "supply at least one package directory"
shopt -s nullglob
packages=()
for dir in "$@"; do packages+=("$dir"/*.deb); done
(( ${#packages[@]} > 0 )) || die "no packages found; build debs first"
shopt -u nullglob

repo=$(cd "$(dirname "$0")" && pwd)
[[ ! -e $out && ! -L $out ]] || die "$out already exists"
mkdir -p "$(dirname "$out")"
temp=$(mktemp -d "$(dirname "$out")/.zeropage-feed.XXXXXX")
trap 'rm -rf -- "$temp"' EXIT

if [[ -n ${REPO_KEY:-} ]]; then
    export GNUPGHOME="$temp/gnupg"
    install -d -m 700 "$GNUPGHOME"
    printf '%s\n' "$REPO_KEY" | gpg --batch --quiet --import
    unset REPO_KEY
fi
fingerprint() { awk -F: '$1 == "fpr" && !found++ {print $10}'; }
actual=$(gpg --batch --with-colons --list-secret-keys "$signer" | fingerprint)
[[ $actual == "$signer" ]] || die "the requested primary key cannot sign here"
upstream=$(gpg --batch --with-colons --show-keys "$repo/gh0st-archive-keyring.pgp" | fingerprint)
[[ -n $upstream && $signer != "$upstream" ]] || die "use a separate ZeroPage archive key"
gpg --batch --export --export-options export-minimal "$signer" > "$temp/archive.pgp"
[[ -s $temp/archive.pgp ]] || die "could not export the archive key"

# Authenticate an earlier snapshot before reusing its packages.
export REPO_PREV=
if [[ -n ${ZEROPAGE_FEED_PREVIOUS:-} ]]; then
    previous_url=
    case $ZEROPAGE_FEED_PREVIOUS in
        https://*)
            previous_url=${ZEROPAGE_FEED_PREVIOUS%/}
            [[ $previous_url == "${uri%/}" ]] || die "previous HTTPS snapshot must use the same feed URI"
            previous="$temp/previous"
            mkdir "$previous"
            ;;
        *) previous=$(cd "$ZEROPAGE_FEED_PREVIOUS" && pwd -P) ;;
    esac
    fetch=(curl --silent --show-error --fail --location --proto '=https' --proto-redir '=https' --retry 2 --max-time 180)
    for s in stable edge; do
        dist="$previous/dists/$s"
        if [[ -n $previous_url ]]; then
            mkdir -p "$dist"
            "${fetch[@]}" --output "$dist/InRelease" "$previous_url/dists/$s/InRelease"
        fi
        sqv --keyring "$temp/archive.pgp" --output "$temp/$s.release" --cleartext "$dist/InRelease"
        grep -Fxq 'Origin: ZeroPage' "$temp/$s.release" || die "previous snapshot has the wrong origin"
        grep -Fxq "Suite: $s" "$temp/$s.release" || die "previous snapshot has the wrong suite"
        index=main/binary-arm64/Packages.xz
        hash=$(awk -v path="$index" '$3 == path { print $1 }' "$temp/$s.release")
        [[ $hash =~ ^[[:xdigit:]]{64}$ ]] || die "previous index has no SHA-256 checksum"
        if [[ -n $previous_url ]]; then
            mkdir -p "$(dirname "$dist/$index")"
            "${fetch[@]}" --output "$dist/$index" "$previous_url/dists/$s/${index%/*}/by-hash/SHA256/$hash"
        fi
        printf '%s  %s\n' "$hash" "$dist/$index" | sha256sum --status -c
        python3 - "$previous" "$dist/$index" "$previous_url" <<'PY'
import hashlib
import lzma
from pathlib import Path
import re
import subprocess
import sys
from urllib.parse import quote

site, index = map(Path, sys.argv[1:3])
url = sys.argv[3]
for record in lzma.open(index, "rt", encoding="utf-8").read().split("\n\n"):
    if not record.strip():
        continue
    fields = {
        key: value
        for line in record.splitlines()
        if ": " in line and not line[:1].isspace()
        for key, value in [line.split(": ", 1)]
    }
    relative = Path(fields["Filename"])
    package = (site / relative).resolve()
    if (relative.parts[:2] != ("pool", "main") or ".." in relative.parts
            or not package.is_relative_to(site / "pool")
            or not re.fullmatch(r"[A-Za-z0-9._+~/:%-]+[.]deb", str(relative))):
        sys.exit("error: the previous index contains an invalid package path")
    if url and not package.is_file():
        package.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run([
            "curl", "--silent", "--show-error", "--fail", "--location",
            "--proto", "=https", "--proto-redir", "=https", "--retry", "2",
            "--max-time", "180", "--output", str(package), f"{url}/{quote(str(relative))}",
        ], check=True)
    with package.open("rb") as source:
        if hashlib.file_digest(source, "sha256").hexdigest() != fields["SHA256"]:
            sys.exit(f"error: old package checksum failed: {relative}")
PY
    done
    REPO_PREV="file://$previous"
fi

stage="$temp/snapshot"
REPO_ORIGIN=ZeroPage REPO_SIGNER="$signer" "$repo/publish.sh" "$suite" "$stage/apt" "$@"
install -D -m 644 "$stage/apt/zeropage-archive-keyring.pgp" "$stage/setup/zeropage-archive-keyring.pgp"
cat > "$stage/setup/zeropage.sources" <<EOF
Types: deb
URIs: ${uri%/}
Suites: $suite
Components: main
Architectures: arm64
Signed-By: /etc/apt/keyrings/zeropage-archive-keyring.pgp
EOF
mv -T -- "$stage" "$out"
