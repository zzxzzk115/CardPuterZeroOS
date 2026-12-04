# Developer handoff

`HANDOFF.md` is the entry point for a developer or coding agent taking over this fork. Update it at a handoff even when the work is incomplete. Keep it concise enough to read in one pass.

## Before switching environments

1. Record the branch, `git rev-parse HEAD`, the upstream base or imported commits, and `git status --short`. Record which work was intentionally left pending.
2. Transfer the actual changes. Prefer a local checkpoint commit and a user-authorized remote push, or transfer a Git bundle containing the checkpoint branch. For a Git bundle use `git bundle create /path/to/zeropage-handoff.bundle zeropage`. Check that new files and binary font assets are included before creating the bundle. Git bundles include committed history only.
3. Record exact commands for the checks that ran, their results, and which hardware checks remain. Put usable artifacts in a destination the next operator can access. `os/out/`, local build logs, and the Docker work volume are generated locally and are not part of the Git transfer.
4. Record upstream features awaiting the owner's choice. The next agent can fetch and review those changes before the choice arrives.

## In the receiving environment

1. Read `AGENTS.md` and `docs/ai/HANDOFF.md`. Compare the received branch and commit with the handoff. If a bundle was provided, clone it with `git clone /path/to/zeropage-handoff.bundle -b zeropage`.
2. If the clone does not already have an `upstream` remote, add it with `git remote add upstream https://github.com/therezor/CardPuterZeroOS.git`.
3. Confirm a Docker backend serving `linux/arm64` and install `jq`. Use `docker info` to check the backend. On macOS, Colima is an option. The companion USB flashing tool runs on the host and is only needed when writing a card.
4. Review the recorded changes and rerun the smallest applicable check before editing. See [Building the Gh0st OS image](../image-build.md) for full build steps.
