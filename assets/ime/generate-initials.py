#!/usr/bin/env python3
"""Build the abbreviation table from the pinned Rime Pinyin dictionary."""

import sys
from collections import defaultdict
from pathlib import Path


def main(upstream: Path) -> None:
    base = Path(__file__).parent
    full_pinyin = {}
    for line in (base / "pinyin.tsv").read_text(encoding="utf-8").splitlines():
        code, *words = line.split("\t")
        full_pinyin[code] = set(words)

    ranked = defaultdict(dict)
    for line in upstream.read_text(encoding="utf-8").splitlines():
        fields = line.split("\t")
        if len(fields) != 3:
            continue
        word, reading, weight = fields
        syllables = reading.split()
        if not 2 <= len(syllables) <= 4 or not weight.isdecimal():
            continue
        if word not in full_pinyin.get("".join(syllables), ()):
            continue
        code = "".join(syllable[0] for syllable in syllables)
        if code.isascii() and code.isalpha() and code.islower():
            group = ranked[code]
            group[word] = max(int(weight), group.get(word, 0))

    with (base / "pinyin-initials.tsv").open("w", encoding="utf-8", newline="\n") as table:
        for code, group in sorted(ranked.items()):
            words = sorted(group, key=lambda word: (-group[word], word))[:12]
            table.write("\t".join((code, *words)) + "\n")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: python3 generate-initials.py path/to/pinyin_simp.dict.yaml")
    main(Path(sys.argv[1]))
