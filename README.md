<a id="runners"></a>

# Crewshed

Generic GitHub Actions self-hosted runner images and Crewshed, the app that runs
them. The app's installer, bundle and executable still carry its former name,
Marshal; [Crewshed host names](./docs/core/host-names.md#where-the-old-names-remain)
says where else that name remains.

The repository holds one runner image, the Rust library `crewshed-core` that runs it
for several repositories, and Crewshed, a Windows notification-area app whose
resident agent runs that library from a Windows machine with Docker Desktop. Each
release after the CLI recovery release ships Marshal with a per-user MSI.

Development builds include the [`crewshed` command line](./docs/core/command-line.md#what-is-built)
and its core service. They can restart runners after current jobs finish and
cancel a pending wait. Neither executable ships in a release.
The `marshal` command line ended with the
[last command-line release](./docs/core/release-artifacts.md#the-last-command-line-release),
though the axpc host still runs the command line until it moves to the app.
[Windows Runner Host](./docs/runner-hosts/index.md#windows-with-docker-desktop) owns the operator
procedure, including how a host moves to the app, and states what has and has
not been verified on a real host. The
library checks a host configuration, builds the runner image, runs a host's pools,
and exports what a diagnostics-enabled pool left. On the axmc host, an Apple silicon
Mac, the library runs each Linux and macOS pool's jobs in a fresh Tart VM of its OS
that is cloned from a golden VM, on Softnet, with no Docker Desktop, and builds the
golden VMs. Since 0.3.0 the Mac app in its signed, notarized disk image is the way axmc
runs its runners; running it on a real Mac has not been verified yet. The first release
after M4's pull request 2 also carries the update archive that the Mac app updates from.
[macOS Runner Host](./docs/runner-hosts/index.md#macos-with-tart) owns that runtime and
states what has and has not been run on the Mac.

This repository is public. Its GitHub Actions CI and review jobs run on
GitHub-hosted runners, never on a self-hosted one; see
[the CI runner policy](./docs/security/workflow-permissions.md#self-hosted-runners-stay-out-of-this-repositorys-own-jobs).

## Development

Prepare these tools to work on the repository:

- **mise**, which pins every tool the checks use, as
  [`mise.toml`](./mise.toml) declares.
- **The Rust toolchain** that [`cli/rust-toolchain.toml`](./cli/rust-toolchain.toml)
  pins, for the library and the app.

Read these guides before making a change:

- [Development setup](./docs/operations/development-setup.md) — install the
  pinned tools and the Rust toolchain.
- [Contributor agreement](./AGENTS.md) — working rules for agent sessions.
- [Development workflow](./docs/agent-work/change-delivery.md) — independent
  review of the current plan before ordinary approval, pre-push review before
  the first push, and a completed posted post-push review of the current
  change before ready. The guide covers verification and delivery, including
  the separately authorized draft exception; the same gates apply without an
  agent.
- [Testing](./docs/conventions/testing.md) — the check commands and what CI runs.
- [Directory structure and technologies](./docs/conventions/directory-structure.md)
  — where runner material lives and what it is built with.
- [Engineering documentation](./docs/index.md) — find the subject that owns a runner, app, or release decision.
- [Where to document a change](./docs/conventions/documentation.md#choose-the-owning-subject) — choose the owner for a new or changed claim.

## Related links

- [REVIEW.md](./REVIEW.md) - the review policy
- [Windows Runner Host](./docs/runner-hosts/index.md#windows-with-docker-desktop) - running the
  axpc host
- [macOS Runner Host](./docs/runner-hosts/index.md#macos-with-tart) - running the axmc
  host
