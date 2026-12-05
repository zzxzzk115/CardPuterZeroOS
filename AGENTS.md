# ZeroPage OS

## Working on this fork

- The personal development branch is `zeropage`. Start with `git status --short --branch` and read [the current handoff](docs/ai/HANDOFF.md) before editing.
- Keep local feature work separate from upstream imports. To review upstream, run `git fetch upstream --tags`, then report the available features, required dependencies, and any behavior changes. Ask the owner which changes to take before cherry-picking, merging, or copying upstream changes. Import only the selected changes and record their upstream commits in the handoff.
- Keep UI translations separate from application IDs, commands, and on-disk names. First-boot and Settings use `en` and `zh-CN` as display languages. Standard user directories retain their English filesystem names.
- Verify image changes with the repository's `fetch`, `debs`, `image release`, and `check release` steps as applicable. Keep image creation and physical device flashing separate. Confirm the exact disk and obtain permission to erase it before writing.

## English and Simplified Chinese

- Complete both `en` and `zh-CN` for every user-facing change, whether developed in ZeroPage or imported from Gh0st OS. Include the translations with the feature in the same change.
- Show system-owned copy only in the selected language. Use English before the first language is selected, then use the saved preference for setup, boot, shutdown, and the running interface. Both language pickers use native labels in either interface language, `English` and `简体中文`. Keep the brand name `ZeroPage OS` intact in both languages.
- Cover each screen and interaction the feature adds or changes, including menus, shortcuts and help, setup, permission prompts, confirmation dialogs, loading and progress, empty states, notifications, validation, and errors. Translate message templates before inserting dynamic values. Preserve app IDs, paths, user-provided names, and other data passed to the system.
- Keep both `assets/locale/*.tsv` packs current and run `python3 scripts/check-i18n.py`. Review text assembled from variables and passed between processes, since the checker covers selected call sites and metadata.
- Walk through the feature in both languages from its normal entry point. Check at least the success, cancel, and failure paths that apply, and review how the text fits on the Cardputer Zero LCD. Record any verification that needs real hardware in the handoff. Third-party app content and raw system logs keep their original text.

## Handing off work

Follow [the handoff procedure](docs/ai/README.md). Update `docs/ai/HANDOFF.md` before handing the task to another environment. Keep credentials, device addresses, raw user data, and private log contents out of tracked handoff notes.
