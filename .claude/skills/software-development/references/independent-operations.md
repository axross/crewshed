# Independent Operations

When several operations could share a turn, test dependencies first.
Group the calls whose inputs and purpose are already known.

## What a Turn Is Billed For

Batching independent operations can avoid another trip through the model.
The cost difference depends on input, cache writes and reads, and generated
output. Tool results that enter a later request contribute to its input. To evaluate savings for a task, compare the total cost of all
requests and the observed wall time under comparable conditions.

## The Dependency Test

Before any operation runs, can you specify every candidate's target, arguments and necessity?
If so, issue them together. Otherwise defer each dependent operation until the turn after its prerequisite returns.
Adding unrelated operations to a batch cannot supply the missing result.

**Good Example:**

> A change has already been located in two files. Both diffs and the
> project's contributor guide are needed to assess it. Their paths and the
> need for each read are known before any result returns, so read them
> together.

**Bad Example:**

> A search across the repository for where a function is defined, paired in
> the same turn with an attempt to open the file the search has not returned
> yet. The second operation has no target until the first one's result
> exists, so pairing them buys nothing — the second call is guaranteed to
> miss or hit whatever placeholder path stood in for the real one.

## Why No Target Number Is Given

Batch only what the task needs, even a single read.
A quota invites speculation and adds irrelevant input to later requests.

## Beside Change Management's Incremental Steps

[Make Incremental Changes](./change-management.md#make-incremental-changes)
makes verification of the current step a prerequisite for starting the next,
including steps that modify different files. Within the current step, independent
reads or checks on the same fixed material can share a turn.
