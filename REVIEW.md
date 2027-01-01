# Code review policy

This repository's review policy applies only to reviews. It complements the
[Code Review](./.claude/skills/code-review/SKILL.md) methodology and takes
precedence over conflicting reporting instructions. [AGENTS.md](./AGENTS.md)
and the Amp review assignment direct reviewers here. Claude CI uses the
[trusted merge target's policy](./docs/security/workflow-permissions.md#trusted-review-instructions).
Proposed changes to the policy are review material only.

Check the reviewer-origin result against this policy.
[Post-push review](./docs/agent-work/independent-review.md) owns provider
invocation and completion evidence. Its
[Review coverage evidence](./docs/agent-work/independent-review.md#review-coverage-evidence)
states what availability and unobserved provider input establish. Code Review's
[Posted and CI Reviews](./.claude/skills/code-review/SKILL.md#posted-and-ci-reviews)
section owns the default posted-review rules.

Code Review's
[Mandatory Checks](./.claude/skills/code-review/references/posted-review-policy.md#mandatory-checks)
section governs how strictly a posted review runs. In a pull request review,
review the acceptance criteria carried in the pull request body's **Acceptance
criteria** section. Do not open the tracking issue to find them. Report a
missing section as a finding. A review before a pull request exists uses
the criteria its assignment carries.

## Adopted review arrangements

Substantive checks apply to every route. These arrangements replace conflicting
presentation and reporting-scope defaults in this file and Code Review:

- **Direct review** — for Claude Code and Codex, including trials, the
  [direct review posting rules](./docs/agent-work/direct-review.md#submit-one-advisory-review)
  take precedence over conflicting reporting defaults. Use the trusted
  default-branch policy.
- **Ordinary Claude Code alternative** — follow the
  [local assignment and reporting rules](./docs/agent-work/independent-review.md#ordinary-claude-code-alternative).
- **Codex GitHub App** — accept native priorities, inline findings, summaries, no-findings
  responses, and provider boilerplate. No Important/Nit conversion, formal
  review object, zero tally, affirmative per-check assertions, or proof of
  lower-priority completeness is required. The native high-priority reporting
  filter is accepted, not an explicit unchecked-material limitation. Preserve
  every actual finding, including P2/P3, with its identity, priority, citations,
  and disposition; native acceptance never dismisses it. A final thumbs-up
  reaction can confirm a clean round only under Development Workflow's
  request, material, and terminal-result correlation.
- **Claude CI** — accept the official code-review plugin's native presentation
  and reporting scope. Inline findings alone or a standalone no-findings
  comment can complete an advisory review. No formal review, severity labels
  or tally are required. Post findings without a usable diff anchor and explain
  why they lack one. Report any unchecked required scope and the reason in a
  pull request comment, even with no findings. Apply the
  [publication failure rule](#claude-ci-publication-failures) to each inline.
  Its reviewer also follows [Claude CI reviewers](#claude-ci-reviewers).
- **Amp** — submit one COMMENT-type review, never APPROVE or REQUEST_CHANGES.
  Post all diff-anchored findings inline with one summary in that review.
  Keep Code Review's all-findings and summary rules,
  including the opening Important/Nit tally (`0 important, 0 nits` when clean).
  Include the `<!-- ai-agent -->` marker, child thread URL and reviewed commit
  in the summary because the child shares the author's GitHub account.

Code Review's
[Project-Adopted Review Arrangements](./.claude/skills/code-review/references/posted-review-policy.md#project-adopted-review-arrangements)
and the project's
[Review coverage evidence](./docs/agent-work/independent-review.md#review-coverage-evidence)
and
[Ready Gate](./docs/agent-work/independent-review.md#ready-gate)
state what accepting a native scope establishes and how it bears on readiness.

## Claude CI publication failures

If any inline submission fails or remains unconfirmed at its intended
anchor, publish a top-level comment identifying each affected finding and
location. Explain the uncertainty and link any disputed post. The round
remains incomplete even if other posts succeed or a pending comment appears
later. [Claude CI reviewers](#claude-ci-reviewers) says how to avoid duplicate
posts.

## Claude CI reviewers

These rules apply to a Claude CI round, its subagents included, beside what the
workflow's prompt states.

The job writes `pr.diff`, the pull request diff with three lines of context, and
`head.diff`, the same change with every line of each changed text file. The
prompt gives their paths. Head content of a changed file is in `head.diff`. The
checkout holds the default branch, so its copy counts only for a file that
`head.diff` does not list, or lists with a mode change alone.

**Guidelines:**

- MUST read this policy, the Code Review skill and `pr.diff`, less
  [proven skill copies](#installed-skill-copies), to their last lines before
  judging the change. A read by a subagent of the round counts.
- MUST read, before posting, each required file that would otherwise be named as
  unread. MUST name a required file that was skimmed or read in part, and say
  why.
- MUST treat tests and documentation as required material, whatever their length.
  MUST NOT list unrelated unchanged lines as unread.
- MUST read a file that `pr.diff` shows as moved into a skill directory from
  elsewhere. MUST NOT wait for the merge check that proves the copies, because
  the requesting run confirms it.
- MUST check delivery before retrying a post, and MUST NOT duplicate a published
  or pending comment.
- MUST start no line of a posted comment after the first with `#`, because Claude
  Code refuses such a command.

## Severity labels for posted reviews

Direct review and Amp use Code Review's [two labels](./.claude/skills/code-review/references/posted-review-policy.md#two-label-severity),
**Important** and **Nit**. Claude CI and the Codex GitHub App keep their native presentation.
Preserve each posted finding with its original priority and citations.

In this repository, a hard project rule is every rule that a skill whose
`description` matches the changed files states as required, and every applicable
rule that the project conventions, such as [Security](./docs/security/index.md),
state as required. The rule counts with the word MUST or without it: a plain
instruction, such as "Flag ..." or "Do not ...", states a requirement. A rule
worded with MUST or MUST NOT is always hard, whatever other words it holds.
Otherwise, advice worded with SHOULD, MAY, "prefer" or "normally" is a
recommendation and not a hard rule. Hard rules are subject to registered deviations in the
[Agent Skills register](./docs/agent-work/skill-exceptions.md#the-register).
Code Review's
[Two-Label Severity](./.claude/skills/code-review/references/posted-review-policy.md#two-label-severity)
section names the other exceptions, and the
[reporting exclusions](#reporting-exclusions) below are this repository's
do-not-report list.

Flag each applicable hard-rule or acceptance-criteria violation under
[Mandatory Checks](./.claude/skills/code-review/references/posted-review-policy.md#mandatory-checks).
Direct reviewers and Amp MUST label each such violation Important, including missing acceptance
criteria.

## Mandatory checks

Run the following checks on every review and raise findings within their scope:

- **Skills and project conventions conformance** - verify the change against
  every skill whose `description` matches the changed files and every applicable
  project convention. Honor the
  [Agent Skills register](./docs/agent-work/skill-exceptions.md#the-register).
  Code Review's
  [Mandatory Checks](./.claude/skills/code-review/references/posted-review-policy.md#mandatory-checks)
  and
  [Acceptance Criteria](./.claude/skills/code-review/references/review-lenses.md#acceptance-criteria)
  lens state how to cite a violation and what external-evidence absence is not.
- **Acceptance criteria** - assess every criterion in the pull request body
  under [Code Review's review lenses](./.claude/skills/code-review/references/review-lenses.md),
  Acceptance Criteria boundary, which also covers external verification.
  Contributor verification and required evidence remain separate readiness obligations in
  [Out-of-tree acceptance evidence](./docs/agent-work/acceptance-evidence.md).
- **Public-repository safety** - this repository is public and is meant to hold
  nothing that identifies a person or a machine. Verify the
  [safety lenses](#public-repository-safety-lenses) below for every changed
  file in [required scope](#installed-skill-copies), apply the
  [VM runtime lenses](#vm-runtime-lenses) to a change of the axmc Linux VM
  runtime, and apply the [language lenses](#language-lenses) for each kind of
  file in the diff.
- **Refactoring opportunities** - examine changed code, scripts, workflow
  definitions, and documentation for concrete ways to simplify
  responsibilities, remove duplication, or reduce unnecessary complexity. Code
  Review's
  [Refactoring Opportunities](./.claude/skills/code-review/references/review-lenses.md#refactoring-opportunities)
  lens states how to report an opportunity and where the check stops.

Code Review's
[Mandatory Checks](./.claude/skills/code-review/references/posted-review-policy.md#mandatory-checks)
section governs each finding's `file:line` evidence and fix.
[Posted labels](#severity-labels-for-posted-reviews) depend on the provider.
Code Review's
[Acceptance Criteria](./.claude/skills/code-review/references/review-lenses.md#acceptance-criteria)
lens and the project's
[Ready Gate](./docs/agent-work/independent-review.md#ready-gate)
state how the acceptance-criteria check's code-inspection limit relates to the
contributor's verification.

## Public-repository safety lenses

Each lens is a hard project rule.

- **No credentials or host-identifying values.** No token, key, password,
  registration or JIT configuration, `.env` value, internal hostname, IP
  address, LAN address, machine or user name, home-directory path, email
  address, or account name is committed, in a file, a default, an example, a
  comment, or a test fixture. The public maintainer handle and the owner and
  repository names of this repository and of `axross/skills` are allowed, and so
  are the default runner labels `axpc` and `axmc`, the two committed host labels,
  kept by the maintainer's decision, and the macOS signing team ID and designated
  requirement that the signing guide may record, and the maintainer's update-feed
  public key in `app/crates/feed/application-feed.json` and the coexisting installer's
  `app/crates/app/tauri.conf.json`, the separate release-verification
  public key in `app/crates/feed/release-public-key.txt`, and the tests that pin
  each, as Security records (see
  [Security](./docs/security/disclosure.md#nothing-identifying-or-secret-is-committed)).
  Verbatim third-party licence and copyright text in the notices under
  `app/notices/` and the licence copies they draw on, the crates' published
  repository URLs in those notices, and `docs/app/notices.md`'s references to a
  third-party crate's public repository are the exception Security records for
  personal names, account names and email addresses, so they are not reported; such
  a name or address anywhere else still is.
  An example uses an obviously fake
  placeholder (`<owner>`, `<repo>`, `example.invalid`). A value a runner needs
  is read from the environment or a prompt at run time.
- **No values specific to the repository this code was extracted from.** The
  runner material is generic. An owner, repository, image, container, volume,
  or scheduled-task name belonging to a particular consumer is a parameter,
  never a literal. The default runner labels `axpc` and `axmc` are the two
  exceptions.
- **No self-hosted runners for this repository's own jobs.** Every workflow
  here uses a GitHub-hosted runner (`ubuntu-latest`, `ubuntu-24.04-arm`,
  `windows-latest`, `macos-latest`, or another hosted label).
  A `runs-on` that names `self-hosted`, or a label only a self-hosted runner
  carries, is a finding. A runner image or host script in this repository is a
  product the repository ships, not a runner it uses.
- **Actions are named by a major tag and locked.** Every `uses:` of an action
  names a major tag (`uses: owner/action@v1`), the one documented full tag, the
  verify action's, or `$/.github/actions/<name>` for a
  composite action of this repository. A commit SHA, an undocumented full version
  tag or a `./.github/actions/` reference there is a finding, and
  `mise run check:action-references` fails on each. The commit each tag stands for
  is in `.github/workflows/actions.lock`, and a change to a reference carries its
  lockfile change. Read a lockfile change this way, with
  [Locking the actions that workflows run](./docs/security/actions-lockfile.md)
  for the procedure:
  - the entries are generated by `gh actions-lock` and never edited by hand, and
    `gh actions-lock --verify` passes (Actions Merge Checks runs it);
  - each changed commit is read through its upstream comparison, not accepted
    because the tag is the same;
  - an action on a secret, token or signing path is called out by name in the
    review: `anthropics/claude-code-action`, `jdx/mise-action` and
    `actions/attest`, and every action they pull in, which the lockfile lists as
    a transitive entry (`oven-sh/setup-bun` under the Claude action).

  A full commit SHA stays for a reusable workflow of another repository, which
  the lockfile does not record. A `docker://` reference takes an image digest and
  an executable download a checksum verified before it runs. Honor the
  [pinning exceptions](./docs/security/dependency-pins.md#pinning-convention),
  including [major tags for GitHub actions](./docs/security/dependency-pins.md#actions-stays-on-major-tags).
  Claude CI's marketplace plugin is the one [accepted risk](./docs/security/dependency-pins.md#claude-ci-dependency-exceptions).
  Flag any other unpinned download.

- **Least-privilege workflow permissions.** Every workflow declares a
  top-level `permissions:` block that starts from `contents: read`, or that
  grants nothing (`permissions: {}`). A broader scope is granted on the job that
  needs it, is justified in a comment or in
  [Workflow permissions](./docs/security/workflow-permissions.md#workflow-permissions-start-from-read-only), and never on a job that runs
  pull-request-controlled code. `pull_request_target` and `workflow_run` need a
  stated reason. Keep `issue_comment` workflows on the default branch.
- **Cache and volume boundaries.** A runner image, host script, or workflow
  that shares a cache or volume between jobs is judged against the threat model
  in [Shared runner storage](./docs/security/pool-isolation.md#shared-runner-storage-is-a-cache-poisoning-surface): what a job can write for a
  later, more privileged job to read. A volume that crosses a repository, a
  trust level, or a fork boundary, a cache keyed by attacker-controlled input,
  and a cache restored into a job that holds a secret are findings. A shared
  mount is justified where it is declared. A volume of installed toolchains
  (the tool cache, `~/.cargo`, `~/.rustup`) is a finding unless it meets all
  three conditions of the bounded exception in
  [Per-repository isolation](./docs/security/pool-isolation.md#per-repository-isolation-on-a-runner-host): one target repository, no
  deployment-secret job on its labels, and no pull request from a fork on its
  labels. Any volume on an entry whose labels run a deployment-secret job or a
  fork pull request is a finding.
- **Runner registration and lifetime.** A runner is ephemeral and registered
  per job through a just-in-time configuration. A long-lived registration
  token, a runner reused across jobs without a reset, and a container that
  runs privileged, mounts the Docker socket, or mounts the host's home
  directory without a stated need are findings. The one socket that has a stated
  need is the VM-local Docker socket that the axmc VM runtime mounts into the
  runner container of a per-job VM; see
  [Security](./docs/security/vm-isolation.md#the-vm-local-docker-socket). Any other
  socket mount, and any socket mount on axpc, is a finding.
- **Secrets stay out of logs and images.** A secret is never echoed, passed on
  a command line that a process listing exposes, written into an image layer
  (`ENV`, `ARG`, `COPY`), or left in a build cache. Two exceptions for a
  credential are recorded, both in `sign-macos` in `release.yaml`:
  `security`'s password arguments, and `notarytool`'s `--key-id` and `--issuer`
  arguments for the notary key's ID and issuer ID. The `.p8` key reaches
  `notarytool` only as a file path. Any other change to how the key's ID, issuer ID
  or `.p8` reaches `notarytool` is a finding to raise (see
  [Security](./docs/security/disclosure.md#nothing-identifying-or-secret-is-committed)).

## VM runtime lenses

These lenses apply to a change of the axmc VM runtime: `cli/src/runtime/tart/`,
`cli/src/macos/`, `cli/src/golden/`, `cli/src/build/golden_macos.rs`,
`cli/src/build/build_vm.rs`,
`cli/src/image/macos_base.rs`, the golden VMs' provisioning assets, and the macOS
host document. Each is a hard project rule, owned by
[Security](./docs/security/vm-isolation.md#a-linux-job-on-axmc-runs-in-a-per-job-vm)
and the sections after it.

- **No JIT configuration in an argument list.** The JIT configuration reaches the
  guest only on the standard input of a `tart exec -i` call, never with `-t`, and
  inside the VM only the launcher puts it in the Docker client's environment. It is
  never an argument of `tart`, `tart exec`, the launcher or `docker`, never a log
  line, and never part of the VM's image.
- **Guest output is bounded.** Every guest-agent call's captured output is cut off
  at a fixed bound (64 KiB), and the library never parses it beyond its expected form.
  The one exception is the diagnostics export's `docker cp` archive, which
  `VmCopy` streams; the strict archive reader and the bundle limits bound it
  instead. An unbounded read of any other guest call, or a parse that trusts its
  shape, is a finding.
- **Deletion on every failure path.** Every exit from a slot's cycle after the
  clone, and from a build until its rename, deletes that VM within a budget: an
  error, a failed probe, a boot failure, a stop, an interrupt and a timeout. After
  the rename the build VM is the golden VM and is not deleted. A new early return,
  `?` or `break` between the clone and the deletion is checked for it. The shim
  deletes the VM when the liveness pipe closes, which covers a host process that ended at the
  exit deadline or died, and a VM neither deleted is left to the next `start` or
  `build`. No shim or other child inherits the instance lock.
- **The Softnet check and rules on every boot.** Every `tart run` follows a Softnet
  file check and a version check, and carries the two Softnet rules from
  [Security](./docs/security/vm-isolation.md#softnet-confines-a-job-vms-network) and no
  other network option. A boot path that skips the check, a cached result, the
  runtime setting Softnet's SUID bit, and a fallback to Tart's default network
  are findings.
- **No shared directory, clipboard, audio, USB accessories or Rosetta.** Every
  `tart run` turns off graphics, the clipboard, audio and USB accessories, and
  carries no `--dir` and no `--rosetta`. Every Tart call sets `TART_NO_AUTO_PRUNE`,
  gets the runtime's `PATH`, and has a standard output that is not a terminal.
- **The VM-local socket is the only socket.** The VM runtime's job container mounts
  the job VM's own `/var/run/docker.sock` and nothing else of a host, and is never
  privileged. The Docker runtime's run arguments (`job_run_arguments`) carry no
  socket and no bind mount. A mount of any other socket, a host path, a socket on
  axpc, a VM that serves more than one job, and a change to the socket's mount that
  does not raise the image contract version with a new approved fingerprint are
  findings. The image's Docker client and `docker` group id stay equal to the golden
  VM's pins.
- **Names and cleanup stay exact.** Cleanup at `start` matches only the job VMs of
  configured pools by their name form, so it never deletes a golden VM or a build
  VM. Only `build` deletes golden VMs, and only `build` and a build VM's own shim
  delete a build VM. A looser match could delete a VM the runtime does not own.
- **Pins hold.** The base image is pinned by digest, the current pin is never on
  the retired list, Docker Engine, and the runner image's Docker client, come from
  Docker's apt repository at pinned versions after the signing key's fingerprint is
  checked, and the tested Tart and Softnet versions agree between the library and the
  host document. The macOS base is pinned by digest in `MACOS_BASE`, and a bump
  records its macOS version and publication day with it.
- **The golden macOS VM stays closed.** A change to its provisioning
  (`cli/src/golden/macos.rs`, `cli/src/golden/scripts/macos/`, `build::golden_macos`)
  keeps Remote Login and Screen Sharing off, keeps the automatic download and
  installation of macOS updates off, checks the runner archive's SHA-256 against the
  runner record before it unpacks anything, keeps the JIT configuration on the
  launcher's standard input and off every command line, and keeps
  `CREWSHED_TEST_RUNNER` out of release builds. A change that weakens any of these is
  a finding.
- **The macOS VM limit holds.** A macOS slot counts under `PlaceLock` before every
  clone, and `build` before it creates a macOS build VM, and a count that is
  unreadable counts the VM. A clone outside the lock, a path that clones without a
  count, and a change to the counting rule that under-counts are findings.

The Dockerfile lens's rule against `apt-get upgrade` is about the runner image. The
golden VM's provisioning upgrades the base's Ubuntu packages on purpose, so a
rebuild picks up security fixes; that is not a finding.

## Language lenses

Apply the lens for each kind of file in the diff, leaving aside
[proven skill copies](#installed-skill-copies).

- **Dockerfile.** A base image is pinned to a version and, for a shipped image,
  a digest. Layers are ordered and combined so a rebuild reuses the cache, and a
  package-manager cache is removed in the layer that created it. The image does
  not run as root unless the workload requires it, and the reason is stated.
  Downloads are checksum-verified. `ADD` from a URL, `latest` tags, and
  `apt-get upgrade` are findings.
- **Shell.** Scripts start with `set -euo pipefail` (or a stated reason they do
  not), quote every expansion, avoid `eval` and `curl | sh`, and handle a
  missing tool or a failed download explicitly. Untrusted input, such as a
  pull request title or branch name, is never interpolated into a command.
- **PowerShell.** Scripts set `$ErrorActionPreference = 'Stop'`, avoid
  `Invoke-Expression`, pass arguments as arrays rather than built strings, and
  check native-command exit codes (`$LASTEXITCODE`) explicitly, because
  `Stop` does not cover them. A scheduled-task or service definition runs with
  the least-privileged account that works.
- **Workflow YAML.** Expression injection: an untrusted context value
  (`github.event.*.title`, `body`, `head_ref`, a comment body) is passed through
  an `env:` variable and quoted, never expanded inside `run:`. A job has a
  `timeout-minutes`. `concurrency` cancels superseded pull request runs only.
- **Windows command-line installer.** Check the x64 MSI against the
  [installer test boundaries](./docs/security/workflow-permissions.md#windows-command-line-installer-tests).
  Flag any upgrade or component code shared with the Marshal app or the old
  `marshal` command. Check that a standard user silently installs and upgrades
  the MSI in the hosted test, then repeats installation and uninstalls it.
  Check that the test compares installed bytes and product registrations at
  each step, with and without a pre-existing entry on the user's `PATH`.
  Flag changes to the machine `PATH` or loss of pre-existing entries. Marshal
  files and registrations must survive every operation, as must user data.
- **Release workflows.** A change to
  [`release-build.yaml`](./.github/workflows/release-build.yaml),
  [`release.yaml`](./.github/workflows/release.yaml), the release-build job and the
  `Install Blocks` job in `merge-checks.yaml`, the scripts under `.github/scripts/`,
  the release tooling under [`release/`](./release), or `cli/.cargo/config.toml` is
  checked against each bullet of the release record in
  [Security](./docs/security/release-authority.md#a-release-is-published-only-from-a-dispatch-on-main).
  A publish or attest step outside `release.yaml`, a job that both runs the npm tree
  and holds `id-token: write`, an asset other than the app executable
  `marshal-<v>-windows-x64.exe`, the MSI `marshal-<v>-windows-x64.msi`, the Mac disk
  image `marshal-<v>-macos-arm64.dmg`, the Mac update archive
  `marshal-<v>-macos-arm64.app.tar.gz`, the update feed `latest.json` and `SHA256SUMS`, such as a helper binary or a command-line file, a Marshal app MSI custom action
  that runs code other than the start of the installed app under
  `AUTOLAUNCHAPP=True` and the uninstall's deletion of the HKCU Run value `Crewshed`,
  a Marshal app MSI that asks for elevation, writes `PATH`, or shares the `marshal` command's upgrade
  code or a component code, a download that is none of the pinned WiX package, the
  recorded Rust toolchain exception, the recorded `tauri-cli` exception installed at
  the pin `tauri-cli-version.sh` reads, the `tauri-cli` crate archive that
  `update-tool` refuses unless it matches `app/tauri-cli.crate.sha256`, the pinned
  `cargo-deny` that `jdx/mise-action` (a major tag, locked in `actions.lock`) installs in `update-tool`, with
  `install_args: cargo-deny` and `cache: false` (recorded under Security's release
  authority), or the Node that
  `actions/setup-node` installs (recorded under Security's Pinning Convention), or a departure from the record that
  the change does not also make to the record, is a finding. A change that drops
  the build leg's product-version check or its failing run is a finding. An
  `environment:` in any
  job but `release.yaml`'s `sign-update` and `sign-macos`, or in a step, a `.yml`
  workflow or a workflow a pull request runs, a signing secret read by any job or
  step but `sign-update`'s sign step, which reads the two update-feed secrets, and
  `sign-macos`'s `check`, `keychain` and `notarize` steps, which read only the five
  Apple secrets each needs, and a read by either job of the other's secrets, are
  findings. `sign-update` and `sign-macos` are the only jobs that hold either; a
  signing job that joins them brings its rules to this list, to
  `check-release-shape.mjs` and to its test in the same change, and keeps
  [Security's record](./docs/security/release-authority.md#a-release-is-published-only-from-a-dispatch-on-main).
  A job or step that a later job can pass without, such as `continue-on-error`, a
  job-level `always()`, `!cancelled()` or `failure()`, a step condition in
  `assemble-signed`, `update-tool`, `sign-update` or `verify-macos`, or one in `attest`
  or `release` that skips a step, which the shape check does not see, and an attest
  or release job that reads the unsigned set are findings. A change to the identifier `app.axross.marshal`, the team pin, or the
  G2 intermediate's pin without its source and the record's update is a finding.
  The update feed's jobs in `release.yaml` are `update-tool`, `sign-update` and
  `assemble-signed`'s feed steps. The `merge-checks.yaml` dry runs `update-feed-scope`,
  `update-feed-pack`, `update-feed`, `update-feed-app` and `update-feed-app-macos` are
  not release-run jobs, and are findings only if they declare an
  `environment:`, read a secret or publish, or, in `update-feed-pack`, keep an entry rule
  for the Mac update archive that `check-update-archive.sh` holds. Also findings: a feed job in
  `release-build.yaml`; an
  update-feed secret read outside `sign-update`'s sign step; a checkout,
  another action, a package manager or a download in `sign-update`; the signer run
  other than by its hash-checked path under `unshare --net`; a privileged
  command in `sign-update` other than
  `sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0`, run only where
  `/proc/sys/kernel/apparmor_restrict_unprivileged_userns` exists and is not 0,
  in its `userns` step before the sign step, as
  [Security](./docs/security/workflow-permissions.md#feed-signing-lifts-ubuntus-user-namespace-restriction)
  records; the two update-feed secrets on a command line or in output; a
  `latest.json` published without passing the feed check against the committed
  release-verification public key, or left outside `SHA256SUMS` and the
  attestation; a Mac update archive signed or listed in the feed on a hash other than
  the one `sign-macos` output, a feed check hash handed over with `--recorded` for a file
  other than that archive, a `sign-update` that does not need `sign-macos`, and a `tar`
  of the archive in `sign-macos` whose flags differ from the merge checks' pack job's;
  a change to
  `app/crates/feed/release-public-key.txt` without the rotation record and procedure
  that The Update-Feed Key in [Updates](./docs/app/updates.md#the-update-feed-key)
  describes; an accepted advisory added to `app/tauri-cli.deny.toml` without the
  maintainer's review; and a `tauri-cli` pin move without the checksum in
  `app/tauri-cli.crate.sha256`, or an `update-tool` that builds a crate archive it has
  not checked against it.
  M2's Mac signing jobs, `sign-macos` and `verify-macos`, are in `release.yaml`. These
  are findings: a `sign-macos` or `verify-macos` job for the Mac app in any other
  workflow; in `sign-macos`, a read of `APPLE_INSTALLER_P12_BASE64`, a signing tool not called by
  its `/usr/bin/` path, a `codesign --deep`, an app signed without the hardened
  runtime, a timestamp or the identifier `app.axross.marshal`, a disk image made with
  other `hdiutil create` arguments than the app job's, an update archive packed from
  another app than the one the disk image holds or without `COPYFILE_DISABLE=1` and
  `--no-mac-metadata --no-xattrs`, and a notarization result read
  from the exit code instead of the status; and, in the `app-macos` job of
  `release-build.yaml`, a secret, a signing step, a cache, an action but checkout and
  artifact upload, a build that does not carry the release version, or a measured-tools list that leaves out a tool the
  Mac signing scripts call.
  A change that relaxes the record needs the maintainer's review.
- **Rust.** The crates under `cli/` and the app's crates under `app/` have no
  `unsafe` and no panic on an input path (`unwrap`, `expect`, `panic!`,
  indexing). The library collects every error in the order
  [Validation rules](./docs/core/json-validation.md#validation-rules) specifies rather than returning
  the first. A new crate in the `cli/` workspace has an
  entry in [Library dependencies](./docs/core/dependencies.md) and passes `cli/deny.toml`; a new direct
  dependency of an app crate is recorded in [Security](./docs/security/dependency-pins.md#the-apps-dependencies)
  and passes `app/deny.toml`. A new
  procedural-macro crate, such as one a derive feature brings, is flagged for the
  maintainer's review, and so is a new duplicate-version skip. No token or JIT
  configuration reaches a `Debug` form, a log line, an error message, a command
  line, a control-channel response, or, in the app, the page, a view state or an
  event; a new log line or response that could carry
  one unmasked is a finding (see
  [Security](./docs/security/local-agent.md#tokens-stay-out-of-the-log-and-job-clients-end-with-start)).
  A change to a validation rule changes the shared fixtures
  and their expectations in the same change. Give `file:line` evidence as in the other
  lenses.
- **The app's web view.** A change under `app/` is also checked against the app's
  record in [Security](./docs/security/app-trust.md#the-app-surface), its web view,
  capability and token bullets. The content security policy in `tauri.conf.json`
  stays the one Security states in full, and `tauri.conf.json` keeps the web view
  on bundled files with no developer tools in the release build. The four
  capabilities, the main window's and the confirmation window's on both systems and
  the two macOS-only drag capabilities of those windows, together with
  `tauri.macos.conf.json`'s window list and the permission files Tauri generates, keep
  to the permissions Security lists; a permission, a capability or Tauri feature
  added, such as `dynamic-acl`, is a finding. The
  pages stay text-only: `dom.js` refuses `style`, `href`, `src`, `srcdoc`, `action`, `formaction` and
  `on*`,
  and text from the configuration, Docker or the agent is set as text, never as
  markup, with no inline script, remote asset or npm package. No token sits in the
  page, a view state or an event after `token_set` is called. A change to the
  policy, a capability, a permission file, `tauri.conf.json`,
  `tauri.macos.conf.json` or the element builder needs the maintainer's review. The test manifest `build.rs` links into the
  integration tests holds only the version 6 common controls dependency and only on
  a Windows MSVC target; another entry in it, such as an execution level, a second
  `embed-resource` call, or a test skipped or cfg-ed out to avoid it, is a finding
  and needs the maintainer's review.
- **Diagnostics.** A labelled diagnostic container is removed only by a
  finalisation, which tries its export while its clock allows and uses its recorded
  settings, or by the manual recovery. The one exception to the recorded settings is
  a container an earlier process left: no record exists, so a startup with the
  pool's diagnostics on adopts it with the pool's current settings. A path that
  removes one without trying its export while its clock allows, or finalises one
  the backend already retains with a later plan's settings, is a finding. A
  diagnostic VM on axmc is deleted without an export by design in exactly three
  cases: a second SIGINT, a `start` that ends while it still holds the VM (the VM
  shim), and a leftover at the next `start`, each reporting the diagnostic gap. A
  fourth export-less deletion of a VM, or any of the three that reports no gap, is a
  finding (see [Tart backend](./docs/core/tart-backend.md#tart-backend), the paragraph "Evidence a
  VM loses"). The sink checks refuse and never create, repair, or relax.

  Diagnostic warnings and log lines are limited to the gap and the affected
  pool and target (container or VM). Channel answers follow the same
  limit with one exception. Only [v3 diagnostic answers](./docs/core/protocol-v3.md#logs-diagnostics-and-host-checks)
  may also report export destinations and diagnostic counts. These answers may
  also report room for new bundles and operation outcomes. The exception covers
  `diagnostics.collect` results returned by [v3 operation methods](./docs/core/protocol-v3.md#operations).
  Neither warnings nor log lines may reveal individual bundle names or
  diagnostic contents. The same ban applies to every answer.

  The exporter child and each of its clients, the `docker` clients on axpc and
  the `tart exec` clients on axmc, end by their
  deadline and with `start`; a new wait in that path that has no bound,
  or that polls for liveness instead of a closed pipe or a process handle, is a
  finding (see [Diagnostics](./docs/core/diagnostics.md#diagnostics) and
  [Security](./docs/security/local-agent.md#diagnostic-evidence-stays-private)).

- **Image contract.** A change to the run contract, which is the argument lists,
  the launcher, and the labels the library reads, or to what the runner image must
  provide for it, such as a path, user, group, or tool the launcher or a job
  relies on, raises the contract version in `images/actions-runner/Dockerfile`
  and in `cli/tests/build-definition/Dockerfile`, and adds the new version's row
  to `APPROVED_CONTRACTS` in `cli/src/image/contract.rs`. A change that alters
  either without raising the version is a finding, even when `APPROVED_CONTRACTS`
  cannot see it. A runner bump sets the `FROM` line and the `runner-version` and
  `runner-released` labels of both Dockerfiles, sets `DECLARED_RUNNER_VERSION`,
  and adds the release's date and the SHA-256 of its osx-arm64 archive, both from
  the actions/runner release page, to `RUNNER_RELEASES` in
  `cli/src/image/runner.rs`. The
  tests that depend on the declared values read them from the Dockerfiles or the
  library's contract version, so neither change edits any other test; see
  [Image contract](./docs/core/runner-images.md#the-image-contract).
- **Documentation.** A claim about runner behavior is either verified or
  described as planned. A document that describes a file, image, or script
  that does not exist yet says so.

## Installed skill copies

On every route, a copy under `.claude/skills/` that `check:skill-copies` proves
identical to the library is not required reading. Nor is a file that its refresh
removes, or a skill removed together with its lock entry. This covers copies as
material under review, not the skills you apply or a copy that a hand-written
change names as the owner of a rule.
[Proven skill copies](./docs/agent-work/independent-review.md#proven-skill-copies)
states what proves a copy. It does not apply to a pull request that changes that
check, its test, or the tasks and job that run it.

`goal-driven-development` and `multiagent-orchestration` belong to the maintainer's
[personal set](./docs/agent-work/skill-installation.md#the-personal-set) and are not
installed here. Their absence is not a coverage gap.

## Reading beyond the diff

Only Claude CI replaces the full-file requirement with the complete diff, less
[proven skill copies](#installed-skill-copies), and
[necessary context at the reviewed revision](./docs/agent-work/claude-ci-review.md#what-a-claude-ci-round-reads).
Skipping unrelated unchanged lines alone leaves no required gap.

[Code Review's review scoping](./.claude/skills/code-review/SKILL.md#review-scoping)
owns boundary checks; its
[Boundary Claims](./.claude/skills/code-review/references/scoping.md#boundary-claims)
section states how to check the owners a change names and the neighbors whose
scope overlaps it. For
installed-skill changes, follow
[Agent Skills](./docs/agent-work/skill-installation.md); installed directories are
generated and must match their selected lockfile inventory.

## Reporting exclusions

In posted reviews, MUST NOT repeat exact mechanical failures from the checks
that [`merge-checks.yaml`](./.github/workflows/merge-checks.yaml) runs through
`mise run check` on every pull request. The exclusion is only the exact
mechanical defect named below:

- Prettier formatting (`mise run format:check`) of Markdown, JSON, YAML, and
  TypeScript files.
- markdownlint (`mise run lint:markdown`), shellcheck (`mise run lint:shell`),
  hadolint (`mise run lint:docker`), actionlint (`mise run lint:actions`), and
  PSScriptAnalyzer (`mise run lint:powershell`) findings on the files each one
  covers.
- The relative-link check (`mise run check:links`).
- The `docs/` structural validators (`mise run check:docs`). Their narrow
  structural findings are excluded; documentation accuracy and ownership are
  not.
- Rust formatting (`mise run format:check`), clippy (`mise run lint:rust`), the
  `cli/` workspace's tests (`mise run test:rust`), and its licence, source, and duplicate checks
  (`mise run deny:rust`). The advisory check runs in its own workflow and is not
  required.
- The app's clippy (`mise run lint:app`), tests (`mise run test:app`), licence,
  source, and duplicate checks (`mise run deny:app`), toolchain pin check
  (`mise run check:app-pins`), lockfile check (`mise run check:app-lock`), main
  window page tests (`mise run test:app-frontend`), the test of the `tauri-cli` pin's
  reader (`mise run test:tauri-cli-version`), and the licence notices check
  (`mise run check:notices`).
- The agreement of `skills-lock.json` with `.claude/skills/`
  (`mise run check:skills`), and of each copy with the library at its recorded
  commit (`mise run check:skill-copies`). A mistake in the library's own text is
  not such a mechanical defect.

MUST report broader rule failures these checks do not establish:

- Design failures.
- Inaccurate documentation.
- Wrong owners.
- Missing coverage.

A linter passing does not show that a Dockerfile, script, or workflow is safe,
only that it is well-formed. Code Review's
[Do Not Report](./.claude/skills/code-review/references/posted-review-policy.md#do-not-report)
section states how far these exclusions reach for checks CI runs that are not
listed, and its
[Report Structure](./.claude/skills/code-review/references/evidence-and-reporting.md#report-structure)
section says that an internal self-review still records a finding that these
exclusions keep out of a posted review.

## Reporting

Reviewers need not enumerate successful checks or files read. Use the
[adopted arrangement](#adopted-review-arrangements) for the provider.
Amp follows Code Review's [Summary Scope](./.claude/skills/code-review/references/posted-review-policy.md#summary-scope)
with the required attribution. Claude CI uses the plugin's native posts
and reports missing coverage or failed delivery on the pull request.

[Review coverage evidence](./docs/agent-work/independent-review.md#review-coverage-evidence)
states when a post-push review is complete, what a quiet review does not
establish and which blockers remain. The
[Ready Gate](./docs/agent-work/independent-review.md#ready-gate)
keeps contributor readiness separate.

**Guidelines:**

- Model-authored review prose MUST NOT include any provider's review trigger
  phrase, documented in
  [the post-push review](./docs/agent-work/independent-review.md#the-post-push-review),
  anywhere in a post, including failure notices. Refer to it by name.
  The Claude workflow matches the phrase anywhere in a comment by a
  [trusted requester](./docs/security/workflow-permissions.md#the-review-gate-admits-requesters-by-association),
  which a session posting under the maintainer's account is, so quoting the
  phrase can start another review. Fixed App status and help text are outside the
  model's control.
