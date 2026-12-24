# Project Documentation

Use the project's instructions for every operation whose invocation depends on its setup, including tests, starting a development server, builds, format, lint and deployment.

Read the contributor guide, usually `README.md` or its equivalent (`CONTRIBUTING.md`, docs site or developer handbook). For vendor behavior in a framework, service or tool, including read-only questions, see [current-docs.md](./current-docs.md).

Consult the guide, ask a human about gaps and record confirmed answers. Repeated discovery wastes time, and documenting a guess spreads the cost to every contributor.

## Consult the Documentation First

The contributor guide is the cheapest authority on intent. A manifest lists available scripts, even ones a contributor should never run.

**Guidelines:**

- MUST read the project's contributor-facing documentation for an operation before performing it, whenever the correct invocation is project-specific rather than universal.
- MUST prefer a documented invocation over one inferred from the manifest, from a sibling project, from a similar toolchain, or from memory.
- SHOULD consult it early — while planning the work — rather than at the moment a command is needed, so a documentation gap surfaces before it blocks progress.
- MUST NOT treat the absence of a documented command as license to invent one; that case is covered by [Ask Instead of Guessing](#ask-instead-of-guessing).

## Ask Instead of Guessing

A zero exit can hide a skipped suite, the wrong environment or missing setup. Only the human can settle the intended invocation when the guide gives no answer.

**Guidelines:**

- MUST ask the human how to perform the operation when the project's documentation does not exist, cannot be found, or is silent on it.
- MUST ask through the human-question channel the harness provides, following the project's own rules for asking a human where it defines them; this reference does not restate them.
- SHOULD frame the question with the most plausible candidate — a script from the manifest, a command from a similar project — as an option to confirm or correct, so the human can answer by selecting rather than by composing.
- MUST NOT substitute the agent's own preferred default for an answer that never arrived, and MUST NOT report an operation as performed as documented when the invocation was inferred.
- SHOULD batch several unresolved operations into one question rather than interrupting repeatedly for each.

## Record the Answer, With Approval

Record a working answer so the next contributor can act without another interruption.

Exercise comes first because readers trust a documented command. Approval comes next because an answer alone does not authorize a documentation change.

**Guidelines:**

- MUST ask the human's approval to add the answer to the project's documentation, once the operation has been performed and observed to work.
- MUST record only the invocation that was actually run and seen to succeed — never an unverified answer, an assumed variant, or a generalization beyond what was exercised.
- MUST write the entry the way the surrounding documentation is written: the command, a concise description of what it does, and when a contributor runs it — legible to a human reader and precise enough for an agent to act on.
- MUST treat this update as a sanctioned documentation improvement rather than out-of-scope drive-by work, since the human's approval is what authorizes it; the scope rules in [change-management.md](./change-management.md) are not a reason to skip it.
- MUST leave the mechanics of landing the update to the project's change-authorization rules: include it in the current change when the task already carries one, and when the task changes nothing otherwise — a question, an investigation, a review — offer the update instead of performing it, so a no-change task stays a no-change task.
- MUST report a documentation gap that was found but not recorded — approval withheld, deferred, or never sought — in the task summary, so the gap stays visible instead of being silently rediscovered later.
