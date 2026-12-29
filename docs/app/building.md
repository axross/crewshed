---
type: Procedure
title: "Building Crewshed"
description: "Which build, manifest and tool pin produce the app on each platform?"
---

# Building Crewshed

## Building the App

The app's workspace is built with Cargo like the `cli/` workspace, and the Tauri crate also needs
a platform web view, so the whole workspace builds only on Windows and, for
[The Mac App](./mac-app.md#the-mac-app), on macOS. The Rust toolchain guide
lists the gates that run without it under [The App Workspace](../core/toolchain.md#the-app-workspace).

The release executable is built with `cargo tauri build --no-bundle` in
`app/crates/app`: Tauri's bundler is not used, because it writes a per-machine
installer and fetches tools this project does not pin, and the release workflows build the
installer. The manifest already carries the feature lists the tool would
write, and the generated permission files are checked in, so a build changes no tracked
file; the Windows job fails if it does, or if it leaves a file that is neither tracked
nor ignored. Tauri links the Visual C++ runtime statically and uses the Universal C
Runtime that Windows 11 includes.

### Select the experimental GPUI build

From `app/` on Windows x64 or Apple silicon, build the same executable with:

```sh
cargo build --locked -p marshal-app --bin marshal-app --no-default-features --features gpui-shell
```

The default feature is `tauri-shell`, which the release workflows use. The
experimental build takes GPUI Kit's unstyled Base layer on the official `gpui`
engine, as [The GPUI Engine](#the-gpui-engine) records. Both shells dispatch the agent, diagnostic exporter and Unix shims before
starting a graphical runtime. They share the session, the installation-location
check and the launcher for child processes.

The GPUI shell owns a Tokio runtime for the session. The foreground event loop
owns the presentation state. Closing the last window leaves the session running.
On Windows, click the notification icon to open Crewshed, or right-click for its
menu. On macOS, use the menu bar icon. Launching the executable again asks the
resident GUI to show its window. **Quit Crewshed** uses the session's runner
policy from either menu. A sign-in launch keeps the session in the tray until
a window is requested.

A window opens some time after it is asked for, so each of the shell's two
windows, the main one and a question's own, is closed, opening or open. Requests
that arrive while one is opening lead to that window. A question that arrives
while the main window is opening has a window of its own. A quit, or the end of
the session, while a window is opening leaves none. A window that cannot open is
logged, the app stays in the tray, and the next request tries again. On Windows
the app releases the display when no window is open or opening.

The main window shows the first pool the agent reports. When the configuration is
missing or cannot be read, a note says so instead. A routing label is read from
the configuration, edited, reviewed and then applied. A refused change keeps the
unsaved label and says why. An unsaved label also survives closing and reopening
the window; with nothing unsaved, the reopened window offers to read the label
again. An action that cannot be taken now stays reachable with Tab and shows its
reason.

The window also shows that pool's token, the repository's or the organisation's:
whether it is set and, while the field is empty, what came of the last save. A
masked field and **Save token** take a new one. An empty field cannot be saved,
and the agent is not asked to store a field of only spaces. The field is emptied
when the token is sent, so a refused one is entered again, when the system
reports the main window hidden, when that window closes or a question takes it
over, and when the pool, the token's owner or whether it can be saved changes.
Undo and redo bring no cleared token back, copy and cut leave the clipboard
alone, and neither the accessibility tree nor the app's log holds a token.

The app's log records these, in every build:

- `Marshal finished launching.` once the tray exists and any window that the
  launch asked for has opened or failed to.
- `Marshal opened its window.` or `Marshal opened a question window.`
- On Windows, `Marshal released the display.` once the release has finished.
- Each failure to open a window, or to attach or release the display, in a line
  that starts `Marshal cannot`.

The merge checks lint, test, build and launch this build on Windows and macOS, as
[Testing](../conventions/testing.md#check-commands) sets out. Release installers
and updates continue to use the Tauri build.

### The GPUI Engine

The shell takes one engine and one layer: GPUI Kit's unstyled Base layer on the
official `gpui` 0.3.0 engine, with `gpui-kit` pinned at exactly 1.1.0. The
maintainer chose the engine on 2026-12-22, for the
[trial](https://github.com/axross/crewshed/issues/265) of whether GPUI can carry
the app.

- **The official engine.** Kit 1.0.0 made it the default, and 1.1.0 keeps it. The
  Cargo feature that selects it is still called `gpui-pre`, after the engine that
  Kit used before.
- **Not the `gpui-pre` crates.** Kit no longer supports them after 0.13.
- **Not GPUI Fast.** It offers the same API with rendering optimisations from
  Kit's authors, but adds a licence exception on macOS and a fork between the app
  and upstream, for a speed gain that nobody has measured here. Kit can switch
  engines later through a Cargo feature.
- **Not the styled component layer.** The app draws its own controls on Base.
- **A young release.** Kit 1.1.0 was one day old when it was chosen. Kit 1.0.0
  uses the same engine, if 1.1.0 has to be left.

The merge checks fail if the component layer, GPUI Fast or a `gpui-pre` engine
crate enters the build. `gpui-pre-macros` is allowed: Kit 1.1.0 takes its own
derive and test macros from it at compile time, whichever engine it runs on.

### The Outcome of the GPUI Trial

The [trial](https://github.com/axross/crewshed/issues/265) was delivered in
three parts: the engine and window handling
([#381](https://github.com/axross/crewshed/pull/381)), the pool and its routing
label ([#283](https://github.com/axross/crewshed/pull/283)) and the token entry.
The table states each criterion of the issue in short. Its tests are under
[`gpui_shell/`](../../app/crates/app/src/gpui_shell) and
[`tests/process/`](../../app/crates/app/tests/process), and its jobs are those of
[the merge checks](../../.github/workflows/merge-checks.yaml). Whether GPUI
carries the app is the maintainer's decision, which this record does not take.

| Part | Criterion                                                                                                                                   | Met | Evidence                                                                                                                       |
| ---- | ------------------------------------------------------------------------------------------------------------------------------------------- | --- | ------------------------------------------------------------------------------------------------------------------------------ |
| 1    | The engine and its reasons are recorded, and the licence check passes for Windows and macOS                                                 | Yes | [The GPUI Engine](#the-gpui-engine); `deny:app` in the `Check` job                                                             |
| 1    | No document says the app uses the old Kit or engine, and the dependency record names the new versions and licence exceptions                | Yes | [The App's Dependencies](../security/dependency-pins.md#the-apps-dependencies); a search of the documents for the old versions |
| 1    | CI lints the build on Windows and macOS, builds it in release mode and launches it without development files                                | Yes | `Test GPUI App`, `Build GPUI Release` and `Launch GPUI Release`, which checks nothing out                                      |
| 1    | On Windows the release build opens a window again after the last one closed and the display was released                                    | Yes | `Launch GPUI Release On windows-latest`                                                                                        |
| 1    | Only the Base layer and one engine are used, and CI fails when that changes                                                                 | Yes | `Test GPUI App`, step `Check The GPUI Engine And Layer`                                                                        |
| 1    | Sign-in starts in the tray, a second launch shows the window, and closing and reopening it leaves one app                                   | Yes | `window_test.rs`, the launch, show and reopen tests; `activation.rs`; `tests/process/channel.rs`; `Launch GPUI Release`        |
| 1    | Requests, questions, failures and a quit during an opening are handled, and the Windows display is not released meanwhile                   | Yes | `window_test.rs`, the tests of a window that is opening or cannot open                                                         |
| 1    | The Tauri app's build, tests and licence notices are unaffected                                                                             | Yes | `Build App` and `Check` jobs of [#381](https://github.com/axross/crewshed/pull/381)                                            |
| 2    | The window shows the pool, saves a label by keyboard and pointer after its review, and keeps the draft of a refused save with the reason    | Yes | `screen_test.rs`                                                                                                               |
| 2    | An unsaved draft survives closing and reopening                                                                                             | Yes | `an_unsaved_draft_survives_closing_and_reopening_the_window`                                                                   |
| 2    | Rust tests on hosted Windows and macOS runners can check layout, contrast and focus                                                         | Yes | `screen_test/sample.rs` in `Test GPUI App`                                                                                     |
| 2    | The review's actions stay inside a narrow window                                                                                            | Yes | `the_reviews_actions_stay_inside_a_narrow_window`                                                                              |
| 2    | Tab reaches each control, and a focused button or unavailable action paints the ring                                                        | Yes | `tab_reaches_each_control_in_order_and_paints_the_ring`                                                                        |
| 2    | Text has 4.5:1 and the ring 3:1 contrast in both palettes                                                                                   | Yes | the two `text_and_ring_keep_their_contrast_…` tests                                                                            |
| 2    | A keyboard user reads why an action is unavailable and cannot activate it                                                                   | Yes | `an_unavailable_action_says_why_and_no_key_or_click_activates_it`                                                              |
| 2    | [#283](https://github.com/axross/crewshed/pull/283) adds no document text naming the old engine or asking for measurements or native checks | Yes | the added lines of its documents                                                                                               |
| 3    | A token saved by keyboard and by pointer reaches the agent, and the window says when it is refused                                          | Yes | `screen_test/token.rs`, from the window to the session; `tests/process/token.rs`, from the session to the real agent           |
| 3    | A token does not survive sending, refusal or hiding, through undo, redo, copy, cut and logs                                                 | Yes | `screen_test/token.rs`; `tests/process/token.rs` for both logs                                                                 |
| 3    | The accessibility tree never holds the token, even while it is typed                                                                        | Yes | `the_accessibility_tree_never_holds_the_token`                                                                                 |
| 3    | A keyboard user reads why the token cannot be saved and cannot save an empty one                                                            | Yes | `an_empty_field_cannot_be_saved_and_the_window_says_why`, `an_action_the_agent_does_not_offer_says_why`                        |
| 3    | This guide lists what the tests could not show as untried                                                                                   | Yes | the list below                                                                                                                 |
| 3    | This guide states for every criterion whether it is met                                                                                     | Yes | this table                                                                                                                     |

A met criterion rests on the tests, merge checks or documents that its row names,
and nobody has looked at the window on a screen. These stay untried:

- Japanese input.
- Use over a remote desktop.
- Screen readers.
- Real font widths, wrapping and display scaling.
- The colour of drawn text, and following the system's light or dark appearance.
- The system clipboard.
- The look and clicks of the tray icon.
- A real sign-in launch on macOS.
- Closing and reopening a real window on macOS.
- Whether a real desktop reports a minimised window as hidden, and macOS a
  covered one, which is what empties the token field.
- Saving a token from this window into a real credential store.

Five limits are known:

- `gpui` 0.3.0 sets no live region, so a screen reader is not told when a message
  changes. This is read from the sources, not tried.
- `gpui` 0.3.0 has no secure text entry: an input method stays on in the masked
  field and may see what is typed there, and macOS secure keyboard entry is not
  requested. This is read from the sources, not tried.
- The window does not wipe a token from memory once it is sent or cleared; it only
  lets go of it.
- On Windows, a window that others cover entirely, or one on a sleeping display,
  still counts as shown, so a token typed there stays in the field. This is read
  from the sources, not tried.
- In a window about 240 pixels high, a long message can push the focused action
  out of view until the user scrolls or presses Tab. The reason under a focused
  unavailable action, such as **Save token** with an empty field, can lie below
  the window until the user scrolls or moves the focus on.

[The App Surface](../security/app-trust.md#the-app-surface) records those that
concern a token.

### The Build Script and the Test Manifest

[`build.rs`](../../app/crates/app/build.rs) declares the commands and has
`tauri-build` write the app's Windows resources, among them a manifest that asks for
version 6 of the common controls. The `common-controls-v6` feature needs it: the menu
and the web view runtime then import `TaskDialogIndirect`, which only that version
exports, and a process gets that version only when its manifest asks. `tauri-build`
links its resource into the binaries alone, so a test executable that links the Tauri
runtime, as `tests/ipc.rs` does, stopped at load with `STATUS_ENTRYPOINT_NOT_FOUND`
(`0xc0000139`) before it ran a test.

When the target is Windows with the MSVC environment, which the script reads from the
target's `CARGO_CFG_TARGET_*` variables and not from the host, `build.rs` also compiles
a manifest holding only that dependency with `embed-resource` and links it with
`cargo:rustc-link-arg-tests`, which Cargo gives to integration test executables. The
`app_unit` integration target compiles the same module tree as the library, including
the update tests that use a mock Tauri runtime. Its executable receives the manifest
alongside the IPC, policy and process integration tests. The app binary and its
`main.rs` tests keep the manifest, icon and version that `tauri-build` supplies.

The feature stays on, and no test is skipped to avoid the manifest. `tauri-build` 2.7
has no option to link its resource into every target; when a release has one, it
replaces this second manifest and the `embed-resource` build dependency.

### The `tauri-cli` Pin

[`app/tauri-cli.version`](../../app/tauri-cli.version) is the one place that sets the
version of `tauri-cli`: one line holding one exact `X.Y.Z`.
[`tauri-cli-version.sh`](../../.github/scripts/tauri-cli-version.sh) reads it and
refuses a file that is a range, a prefix or more than one line, so a loose value
never reaches `cargo install`. The Windows `app` job of
`merge-checks.yaml`, and the Windows leg and the `app-macos` job of `release-build.yaml`, install `tauri-cli` with
`cargo install tauri-cli --version "=<pin>" --locked` under `$RUNNER_TEMP`, with no
cache, so the tool compiles on every run. The release build that W1's installer pull
request (pull request 3) added reads the same file the same way, and so does W4's
`update-tool` job in `release.yaml`, which builds the update signer from the crate archive whose SHA-256
[`app/tauri-cli.crate.sha256`](../../app/tauri-cli.crate.sha256) commits. Do not
write the version anywhere else. To move it:

1. Look up the latest `tauri-cli` release, never recall it.
2. Change the one line of `app/tauri-cli.version`, and run `mise run check:app-pins`
   and `mise run test:tauri-cli-version`.
3. In the same change, write the new archive's line in `app/tauri-cli.crate.sha256`,
   `<sha256>  tauri-cli-<X.Y.Z>.crate`, with the SHA-256 of
   `https://static.crates.io/crates/tauri-cli/tauri-cli-<X.Y.Z>.crate` checked
   against the `cksum` the crates.io index lists for that version, and run
   `mise run test:update-tools`, which fails while the two versions differ.
4. Inspect the archive's `Cargo.lock`. The [signer patch](../../app/tauri-cli.signer-lock.patch)
   upgrades its locked `serde_json` to 1.0.157 before the advisory check and locked build.
   When upstream includes the fix, remove the patch and its application step together.
   If the patch is still needed, regenerate it against the verified lockfile and record
   the new preimage hash. Run the advisory check on the resulting signer lockfile,
   remove obsolete exceptions from [the signer policy](../../app/tauri-cli.deny.toml),
   and bring each new advisory to the maintainer.
5. Check the `tauri` crate's version in `app/Cargo.toml` is one the new tool supports,
   and let the Windows job run `cargo tauri build --no-bundle` against it.

Dependabot does not cover the pin, because it is not a crate of the workspace.
[Security](../security/dependency-pins.md#pinning-convention) records why the install
is an exception to the checksum rule.

The Windows job's timeout is 45 minutes, twice the 20 min 37 s the whole job took on
[#95](https://github.com/axross/runners/pull/95)'s green run, rounded up to whole 5
minutes.
