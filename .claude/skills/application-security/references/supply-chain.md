# Supply Chain

Admit only justified, maintained dependencies. Pin them and prevent unvetted install scripts from running. Review manifests and lockfiles for unjustified additions, excessive weight, transitive risk and arbitrary install-time execution.

## Build Securely

Dependencies execute in builds and at runtime. Require a justified need that standard or platform APIs cannot meet. Reject even the best candidate if maintenance has ended.

- MUST prefer a standard-library or platform API over a new dependency, and weigh ≥ 2 alternatives before admitting one — choosing the most popular, best-maintained, and platform-agnostic option.
- MUST move the manifest and lockfile together in one change and install from the lockfile (e.g., `npm ci`) so every build resolves the versions you tested.
- MUST inspect a new dependency's install scripts (`postinstall`, `preinstall`, `prepare`, `prepublish`) before adding it, and install with lifecycle scripts disabled (`--ignore-scripts`) unless a script is understood and required.
- MUST pin dependency versions through the lockfile rather than leaving floating ranges to resolve at install time.
- MUST confirm a permissive license (MIT / ISC / Apache-2.0) and reject copyleft (GPL / AGPL) where the project's license posture is incompatible.
- SHOULD run the audit command (e.g., `npm audit`) after a lockfile change and resolve or explicitly defer `high` and `critical` findings.
- SHOULD inline the logic instead of adding a dependency that is a thin wrapper around a single function used once.

## CI Action Identity and Exposure

A pinned action can still fetch executable code or influence a later privileged job through its outputs. Review the selected wrapper and the capabilities it receives separately. Even without token input, actions can access the workflow token through their context, checkout can persist Git credentials, and artifact services use separate runtime credentials. A container on a self-hosted runner also shares a host boundary. It is not equivalent to a fresh virtual machine.

See [GitHub's secure-use guidance](https://docs.github.com/en/actions/security-for-github-actions/security-guides/security-hardening-for-github-actions): version tags are a practical choice when the creator is trusted, but remain mutable. Full commit SHAs provide immutable action selection, not proof of safe downstream downloads or artifacts.

- MAY use version tags such as `@v3` for remote actions from trusted publishers, including GitHub's official actions. A full commit SHA and tag-to-SHA evidence are not required for that choice.
- SHOULD select a full commit SHA when publisher trust has not been established or immutable action identity is required. Verify it in the original action repository and retain the release label for deliberate updates.
- MUST assess the action's actual job exposure: context and persisted credentials, secrets, OIDC, writable workspace, runner access and outputs consumed downstream. Neither `permissions: {}` nor absence of an explicit token proves isolation.
- MUST distinguish action-code identity from fetched executable dependencies and artifact/cache trust. A pin or passing repository checks do not establish the origin or safety of transferred content. Concrete admission and update procedures belong to the consuming project's CI operations.

## Dependency Justification

A dependency is a permanent liability — maintenance, security surface, and weight — that outlives the task that introduced it, so admitting one is never a free decision.

- MUST flag Major if the diff adds a new entry to the dependency manifest (runtime or dev dependencies) without a justification. If the project defines a software-development or change-management skill, hold the addition to its dependency rules. Regardless, the author should have considered ≥ 2 alternatives and chosen the most popular / well-maintained / platform-agnostic option.
- MUST flag Major if a new dependency duplicates functionality already available from any of these sources
  - A package already in the manifest
  - A built-in standard-library API of the runtime
  - A built-in platform API already available to the project
- SHOULD flag Minor if the new dependency is a thin wrapper around a single function and the diff only uses one export — inline the logic.

## Lockfile

When the manifest and lockfile drift apart, installs stop being reproducible and CI or a teammate can resolve versions the author never tested.

- MUST flag Critical if the diff modifies the dependency manifest but the lockfile is unchanged, or vice versa — They must move together.
- MUST flag Major if a lockfile change introduces ≥ 50 new transitive packages for a single new direct dependency. That is a signal the dependency is heavyweight.

## Dependency Quality Signals

For each new direct dependency, reviewers SHOULD verify these signals and request any missing from the PR description.

- Recent activity (commits within the last 12 months, ideally)
- Reasonable adoption (loosely: a download/usage count appropriate for the dependency's niche)
- Active issue tracker, no recent unaddressed CVEs
- Type definitions either built-in or available as a companion types package (for a typed project)
- Permissive license (MIT / ISC / Apache-2.0). Flag a Critical on copyleft licenses (GPL, AGPL) when the project's license posture is incompatible with them

- MUST verify direct-dependency quality signals before approving a new dependency, or request the author provide them.

## Postinstall and Lifecycle Scripts

Install-time scripts run arbitrary code on every developer and CI machine before any application code executes, which makes them a favored supply-chain attack vector.

- MUST flag Critical if a new dependency declares a `postinstall`, `preinstall`, `prepare`, or `prepublish` script in its own manifest (visible in the lockfile) that runs a shell command, downloads a binary, or runs the runtime against an arbitrary file. Already-vetted binary-installer dependencies are acceptable. New ones in that category need explicit justification.

## Platform Specificity

A dependency bound to one OS or runtime breaks whichever environment it does not support — either the deployment target or a contributor's machine.

- MUST flag Major if a new dependency is platform-specific (e.g., a single-OS native module) when a platform-agnostic alternative exists. The deployment platform and the development environment must both work.
- MUST flag Major if a new dependency requires a runtime feature not present in the project's minimum supported runtime version (or in a constrained runtime such as an edge/serverless runtime, when the consuming module runs there).

## Transitive CVEs

A single new direct dependency can pull in dozens of transitive packages the author never inspects, and any of them can already carry a known vulnerability.

- SHOULD recommend the author run the npm audit command and report findings before merge when the diff changes the lockfile. `high` and `critical` severities MUST be resolved or explicitly deferred with rationale.
