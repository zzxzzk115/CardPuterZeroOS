#!/bin/bash
set -euo pipefail
install -D -m 644 -t "$1/usr/share/gh0st/locale" \
    "$SRC/assets/locale/en.tsv" "$SRC/assets/locale/zh-CN.tsv" \
    "$SRC/assets/locale/CLDR-LICENSE.txt"
