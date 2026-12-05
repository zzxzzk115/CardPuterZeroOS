# Simplified Chinese pinyin data

The table is derived from [Rime's pinyin_simp dictionary](https://github.com/rime/rime-pinyin-simp/tree/0c6861ef7420ee780270ca6d993d18d4101049d0), which derives from Android PinyinIME. The upstream authors and Apache-2.0 license accompany the data.

ZeroPage joins the syllables for full-pinyin lookup, takes common CJK words and characters, and keeps up to 40 entries per spelling in upstream frequency order.

`pinyin-initials.tsv` uses the first letter of each original syllable for two- to four-syllable words retained in the full table. Each abbreviation keeps up to 12 candidates, ordered by upstream frequency and then by Unicode code point.
Rebuild it with `python3 assets/ime/generate-initials.py /path/to/pinyin_simp.dict.yaml` using the same pinned source.

The optional [Flypy](https://flypy.cc/) double-pinyin layout uses the full table and the same candidate controls.
