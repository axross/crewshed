---
type: Convention
title: "Repository layout and technologies"
description: "Choose the repository path for a runner image, host profile, library, app or release change."
---

# Directory Structure

Where this repository's runner material lives, and the technologies it is built
with. Each document named below owns the detail of its own area; this one only
says where things go.

## Placement Rule

Each path listed in [The Layout](#the-layout) holds what its row says. A change
that adds, removes, or repurposes a runner image, host configuration, library,
app, or release path MUST update that table in the same change;
[Documentation](./documentation.md)'s invalidation table names every other
document such a change corrects. Repository tooling, such as `docs/`, `tests/`,
`.github/`, and the agent directories, is outside the table.

## Technologies

| Area                        | Technology                                                                                                        | Owner                                                                                                         |
| --------------------------- | ----------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Library and app             | Rust, with the toolchain pinned in `cli/rust-toolchain.toml`                                                      | [Rust toolchain and workspaces](../core/index.md) and [Development Setup](../operations/development-setup.md) |
| App window and bundle       | Tauri                                                                                                             | [App](../app/index.md)                                                                                        |
| Runner image                | Docker, on GitHub's runner image                                                                                  | [Windows Runner Host](../runner-hosts/index.md#windows-with-docker-desktop)                                   |
| axmc VMs                    | Tart and Softnet                                                                                                  | [macOS Runner Host](../runner-hosts/index.md#macos-with-tart)                                                 |
| Releases                    | semantic-release                                                                                                  | [Release publication](../releases/publish.md)                                                                 |
| Editor rendering gate       | `playwright-core` and a checksum-pinned Chromium, on Linux x64, under `app/crates/app/tests/render/`              | [Testing](./testing.md) and [App](../app/index.md)                                                            |
| Toolchain, format, and lint | mise, Prettier, markdownlint, shellcheck, hadolint, actionlint, PSScriptAnalyzer, rustfmt, clippy, and cargo-deny | [Development Setup](../operations/development-setup.md) and [Testing](./testing.md)                           |

## The Layout

| Path                            | Holds                                                                                                                                                                       | State   |
| ------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------- |
| `images/actions-runner/`        | The runner image: GitHub's runner image plus build dependencies, pinned by digest                                                                                           | Present |
| `hosts/windows-docker-desktop/` | An example configuration for the axpc host profile, and the reference for its fields                                                                                        | Present |
| `cli/`                          | A Cargo workspace. Its root package is the `crewshed-core` library: reading a host configuration, building the runner image, running a host's pools, and the resident agent | Present |
| `cli/client/`                   | The `crewshed-client` library: message types of [protocol version 3](../core/protocol-v3.md), their schemas, and finding, starting and reaching a core                      | Present |
| `cli/command/`                  | The `crewshed` package: the [`crewshed` command line](../core/entry-points.md#the-command-line-executable), a client of the core service                                    | Present |
| `cli/config/`                   | The private `crewshed-config` library for host configuration validation and the fields the editor displays                                                                  | Present |
| `cli/service/`                  | The `crewshed-service` package: the [`crewshed-core` executable](../core/entry-points.md#the-core-executable), whose code is in the library                                 | Present |
| `app/`                          | The Crewshed desktop app and its resident agent, including the Windows notification-area icon and the Mac bundle; [Crewshed](../app/index.md) owns it                       | Present |
| `release/`                      | The pinned semantic-release tooling that `release.yaml` runs to tag and publish the app's releases                                                                          | Present |
| `hosts/macos/`                  | An example configuration for the macOS host profile, `axmc`, whose Linux and macOS pools run in Tart VMs; see [macOS Runner Host](../runner-hosts/index.md#macos-with-tart) | Present |
