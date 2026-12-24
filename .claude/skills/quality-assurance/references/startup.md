# Startup

Read effective settings. Inheritance can carry both files and configuration. Copying a file into a fresh target leaves that target's defaults in force.

## Resolve the First Process

A valid path can still be unusable. Resolve executable and arguments from the effective launch command, default arguments and supported overrides. Check whether caller arguments replace defaults. Include working directory, search path and any shell and its argument processing. A minimal runtime can lack that shell.

Locate the program and dependencies on the target platform, including script interpreter or dynamic loader and required libraries. Include mounts that replace affected paths. Check traversal, execution, input reads and state writes against ownership and modes under the actual identity, including Linux capabilities that bypass permissions.

Normally exercise the shipped target with its configured user and entry point. Choose a response, supported argument or required write that exposes the specific regression.

## Check a relocated executable

A Linux build produces a static binary at `/out/worker`. The shipped target contains only the root-owned `/worker-bin`, mode `0700`. The version check drops all capabilities and runs as UID 10001. Reject the layout by inspection. The configured `/worker --version` names a missing file. Even a corrected path leaves that user unable to execute it.

With the launch path corrected and mode `0555`, accept the layout on inspection. The user can execute without writing. Confirm startup separately by building the selected target, checking its configured identity and command and passing `--version` through that entry point. Require a version string and exit zero from that same artifact.
