# ZeroPage OS

## Working on this fork

- The personal development branch is `zeropage`. Start with `git status --short --branch` and read [the current handoff](docs/ai/HANDOFF.md) before editing.
- Keep local feature work separate from upstream imports. To review upstream, run `git fetch upstream --tags`, then report the available features, required dependencies, and any behavior changes. Ask the owner which changes to take before cherry-picking, merging, or copying upstream changes. Import only the selected changes and record their upstream commits in the handoff.
- Keep UI translations separate from application IDs, commands, and on-disk names. First-boot and Settings use `en` and `zh-CN` as display languages. Standard user directories retain their English filesystem names.
- Verify image changes with the repository's `fetch`, `debs`, `image release`, and `check release` steps as applicable. Keep image creation and physical device flashing separate. Confirm the exact disk and obtain permission to erase it before writing.

## Handing off work

Follow [the handoff procedure](docs/ai/README.md). Update `docs/ai/HANDOFF.md` before handing the task to another environment. Keep credentials, device addresses, raw user data, and private log contents out of tracked handoff notes.
