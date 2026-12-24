# Conventions and Operations

Improving/changing a page, even as a proposal, also needs [check-setup.md](./check-setup.md) and its format's check: [plain](./check-focused.md) or OKF ([setup](./check-docs.md), [check](./check-root.md)).

## Placing a project rule

Where a violation appears helps identify who needs the rule. A client
missing a field faces a contract violation. A directory layout reviewer applies
a Convention even if a linter enforces it. An operator investigating
a queue backlog needs the Architecture to identify
the producer and consumer before consulting a recovery Procedure.

**Guidelines:**

- SHOULD place an observable guarantee in its Specification and a team's choice among conforming practices in its Convention.
- MUST keep each constraint beside its rationale and link to its owner if documented. Use fixed, durable URLs outside the set. Pin historical citations. You MAY link the original architectural decision record for provenance.

## Permission and execution

In the [deployment Procedure](../assets/docs-example/operating/deployment.md),
the release operator records the prior revision before migrating. A clean
deploy needs five minutes of worker claim-rate checks. If migration
removes data, the operator hands restoration to on-call.

**Guidelines:**

- SHOULD give a Procedure its operator, prerequisites, ordered actions, success signal and recovery path. Walk each branch from the operator's entry using inputs they can obtain, then run the checks for the project’s format and distribution ([pre-OKF](./check-focused.md), [OKF root](./check-root.md) or [export](./check-export.md)).
- SHOULD keep a task-specific permission with its steps. Extract a Policy when several entry points depend on a permission rule that changes independently.
- MUST name adopted scope, exception authority and reopening conditions. Link all affected entries, even manual and emergency paths, to the actual authority. Use fixed, durable URLs outside the set.
- SHOULD give operators separate procedures when their tasks have different prerequisites, success signals or recovery actions.
- MUST state the local stop condition beside a consequential step. A successful recovery command establishes what ran. Permission to run it comes from the project's authority.
- MUST NOT invent an approver or independent permission rule to populate a type.

## Contributor routes

A contributor guide can direct a new maintainer to the setup procedure and a
reviewer to the same convention used by the linter. Each route leads to one
maintained rule.

**Guidelines:**

- SHOULD document each subject's scope and its nearest confusing neighbor. Give a tie-breaker a contributor can apply to a new claim and explain when to add a subject. For instance, a worker-pool cap belongs with dispatch internals unless it promises an outcome to callers.
- SHOULD link the placement convention from durable human and agent entry points and update it when responsibility moves. Link editable callers directly to their governing section.
