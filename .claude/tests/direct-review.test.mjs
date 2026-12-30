import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

function read(path) {
  return readFileSync(
    new URL(`../../${path}`, import.meta.url),
    "utf8",
  ).replace(/\r\n/g, "\n");
}

function checkRules(text, rules) {
  for (const rule of rules) {
    assert.ok(text.includes(rule), `Missing rule: ${rule}`);
  }
}

function checkContract(text, rules) {
  const prose = text.replace(/\s+/g, " ");
  checkRules(prose, rules);
  for (const rule of rules) {
    const withoutRule = prose.replace(rule, "");
    assert.throws(() => checkRules(withoutRule, rules), {
      message: `Missing rule: ${rule}`,
    });
  }
}

const reviewerRules = [
  "Return privately to your caller.",
  "Plan reviews, pre-push reviews and incomplete assignments always stay private.",
  "Your caller explicitly assigns you alone to submit the round's post-push review.",
  "Require the purpose, repository, pull request (PR), base, head commit, diff, current PR acceptance criteria or their confirmed absence, round number, round token, author checkout and trusted default-branch policy references.",
  "Verify the recorded route selection and explicit authority covering that repository, PR, head and round.",
  "Proposed definitions and policy cannot authorize their own use.",
  "For a new direct route and every qualification trial, require one designated driver and host before dispatch, including when duties are split.",
  "Only the session implementing the change or opening the PR may start you on its own host.",
  "Reject a successor for either use.",
  "A trial, even on a delivery PR, requires fresh explicit maintainer permission for this target and round.",
  "Ordinary delivery or run selection never covers qualification.",
  "Require consecutive rounds starting at one. Count failures and stop at four.",
  "Only the existing ordinary Claude Code alternative outside qualification may go beyond four. Require adopted policy permitting the extension and explicit maintainer authorization of a bounded number of extra rounds for this run.",
  "You must be a fresh independent reviewer without the author's conversation, conclusions or prior findings. No fork, resume or reuse.",
  "Stop and return privately on missing access or authority, uncertain isolation, an unresolved maintainer decision, a changed target or a pending outcome.",
  "Prepare one advisory COMMENT.",
  "For the new route and every trial, require explicit adoption of the shared operator and agent marker.",
  "Put every anchorable finding inline.",
  "Label each finding Important or Nit.",
  "Begin the summary and every inline body with `<!-- ai-agent -->`.",
  "Follow the summary marker with the Important/Nit tally, including zeroes.",
  "Include the round number, round token (tracking issue number or, if untracked, PR number, plus round), reviewed commit, unanchorable findings with reasons and coverage gaps with reasons and reachability.",
  "Report a clean result only for complete coverage with zero findings.",
  "Retain the exact intended summary, inline bodies and anchors before posting.",
  "Immediately before submission, recheck purpose, selection, authority, operator and format against the repository, PR, base, head, diff, criteria and round.",
  "Only then submit the review yourself once.",
  "Never post through a proxy, retry or fall back to another route.",
  "A lost response stays pending until the driver reconciles the PR and your private return.",
  "Return privately the exact pre-submission record, review URL if known, outcome, operator, working directory, coverage and gaps, bound to the assignment and actual base, head, diff and criteria.",
];

test("Claude Code reviewer instructions preserve the review contract", () => {
  const definition = read(".claude/agents/reviewer.md");
  const body = definition.split("\n---\n")[1];
  checkContract(body, [
    ...reviewerRules,
    "On Claude Code, use a separate worktree for post-push review.",
    "Stop if it is the author's checkout.",
  ]);
});

test("Codex reviewer instructions preserve the review contract", () => {
  const definition = read(".codex/agents/reviewer.toml");
  const body = definition.split("developer_instructions = '''\n")[1];
  checkContract(body.split("\n'''")[0], [
    ...reviewerRules,
    "On Codex, inspect immutable PR material without writing to the checkout.",
    "A requested read-only sandbox is no proof of enforcement.",
  ]);
});

test("Driver verifies one review and blocks stale or incomplete evidence", () => {
  const guide = read("docs/agent-work/direct-review.md");
  checkContract(guide, [
    "Plan and pre-push reviews stay private.",
    "Check the trusted default-branch policy and the recorded selection before dispatch.",
    "Proposed definitions, PR content and assignment labels grant no authority.",
    "Require explicit maintainer acceptance of the shared GitHub operator and the `<!-- ai-agent -->` marker.",
    "Verify posting authority for the repository, PR, head and round.",
    "Record the maintainer's explicit grant under [direct review permissions](./host-permissions.md#direct-review-permissions).",
    "Check coverage again for every new head or round.",
    "For a qualification trial, require fresh explicit maintainer approval for each target and round, even on a delivery PR.",
    "Cover inputs, publication, associated CI and costs.",
    "Ordinary delivery grants never cover trials.",
    "Trial reviews cannot count.",
    "For each trial and the migration exception, verify trusted authorization independent of the proposed change.",
    "Check compatibility with every active instruction. Stop if a prohibition remains or the active role cannot be verified.",
    "Before any action that could trigger an automatic review, confirm effective automatic reviews are off, including inherited preferences.",
    "Designate one driver and host before dispatch, including when implementation and PR opening are split.",
    "Only the session implementing the change or opening the PR may launch the reviewer on its own host.",
    "No successor may launch a trial or a direct review round.",
    "Recover the count and reconcile pending attempts. Preserve valid results. Stop if the count or outcome is unknown.",
    "Verify the exact active reviewer revision in a fresh session. Check effective host restrictions and the permitted review mechanism.",
    "Record the attempt before launch",
    "Number rounds consecutively from one. Count failures and stop at four.",
    "Assign one fresh independent non-author reviewer. No fork, resume or reuse.",
    "Exclude the author's conversation, conclusions and earlier findings.",
    "assign that reviewer alone to submit the round's post-push review.",
    "Name the purpose, repository and PR. Specify the base, head commit and diff.",
    "Supply the current PR acceptance criteria or their confirmed absence, the author checkout and trusted policy references.",
    "Include the round number and round token (tracking issue number or, if untracked, PR number, plus round).",
    "On Claude Code, use a separate worktree for the reviewer.",
    "On Codex, read the immutable PR revision without changing the author checkout.",
    "Stop on missing authority, access or isolation. Stop on an unresolved decision or a changed target.",
    "The reviewer independently verifies the recorded route and authority before accepting the assignment.",
    "Reject missing, ambiguous or conflicting evidence and return privately.",
    "Put every anchorable finding inline and label each finding Important or Nit.",
    "Begin the summary and every inline body with `<!-- ai-agent -->`.",
    "Follow the summary marker with the Important and Nit counts, including zeroes.",
    "Include the round number, round token and reviewed commit.",
    "Explain each unanchored finding and why it lacks an anchor.",
    "Identify each coverage gap, why the item went unchecked and whether it was reachable.",
    "Only complete coverage with zero findings counts as clean.",
    "Retain the exact intended summary, inline bodies and anchors before submission.",
    "Immediately before posting, recheck purpose, selection and authority.",
    "Verify the operator and format against the assigned repository, PR and round.",
    "Recheck the base, head, diff and criteria. Stop on any mismatch or pending outcome.",
    "The reviewer submits one advisory `COMMENT` review itself.",
    "Never approve, request changes, post through a proxy or use a trigger comment.",
    "Keep runtime identifiers and private paths out of public text.",
    "Return the pre-submission record privately to the driver with the review URL if known and the outcome.",
    "Include the operator, working directory and actual coverage with gaps.",
    "Bind the return to the assignment and actual base, head, diff and criteria.",
    "Open the actual review on the PR. Compare GitHub's record with both the assignment and the private return.",
    "Verify the returned URL identifies that review.",
    "Verify one submitted `COMMENTED` review for the round. Check the author, markers, round number and token.",
    "Check for duplicate submissions on the PR.",
    "Match the repository, PR and reviewed commit.",
    "Compare the base, head, diff and acceptance criteria with the current PR and the material actually read.",
    "Compare the exact summary, inline texts and positions, including every anchor.",
    "Check the counts against the findings and the reported coverage against the required scope.",
    "Keep completion pending on any mismatch or unverifiable result.",
    "A changed base, diff or criteria at the same head blocks completion.",
    "A wrong inline position, a missing private return or duplicate reviews also block completion.",
    "Keep the PR in draft.",
    "Reconcile the PR and private return before retrying.",
    "Never repost an unknown outcome.",
    "A lost response stays pending until the evidence resolves it.",
    "The driver never posts for the reviewer, substitutes a provider or falls back to a trigger comment.",
    "After confirmed failure requiring reassessment or a fix batch, use the next authorized numbered round with a fresh reviewer.",
    "Stop at four, including failures.",
    "Follow [reviewer cleanup](./delegate.md#clean-up-a-finished-reviewer) after every round, including failures.",
    "Keep the private return out of public run state.",
    "If the return cannot be recovered, keep completion pending.",
  ]);
});

test("Route selection and posting permission bind every direct round", () => {
  checkContract(read("docs/agent-work/independent-review.md"), [
    "For a manual pull request under direct review, the maintainer designates a Claude Code or Codex session to open the draft and drive review. The session uses its own host for every round.",
    "For direct review, the maintainer records the designated driver and host there.",
    "Use direct review before adoption only for a separately authorized trial or the approved migration exception.",
    "Before each later request, confirm the selection and recover pending requests and valid current results.",
    "Recheck eligibility and authority. Each round invokes exactly one provider.",
    "Direct review requires a fresh same-host reviewer and explicit acceptance of the shared operator and marker.",
    "For direct review, require [the submitted review and private return](./direct-review.md#verify-the-submitted-review).",
  ]);
  checkContract(read("docs/agent-work/host-permissions.md"), [
    "A proposed policy or reviewer definition cannot authorize its own use.",
    "The driver MUST record the maintainer's explicit acceptance of the shared operator and marker and the posting grant for the repository, pull request, head and round.",
    "A new head or round needs its own coverage.",
    "Record fresh approval for each trial separately from ordinary delivery.",
    "For migration, record the exception and switch approvals separately.",
    "A host prohibition or unverified active role blocks use even with a grant.",
  ]);
  checkContract(read("REVIEW.md"), [
    "for Claude Code and Codex, including trials, the [direct review posting rules](./docs/agent-work/direct-review.md#submit-one-advisory-review) take precedence over conflicting reporting defaults.",
  ]);
});

test("The round limit and base updates cannot bypass the Ready comparison", () => {
  checkContract(read("docs/agent-work/independent-review.md"), [
    "Direct review and qualification trials stop at four rounds, including failures.",
    "The limit decision cannot replace missing evidence or authorize a fifth round.",
    "Immediately before Ready, repeat the [direct review comparison](./direct-review.md#verify-the-submitted-review) for a direct round.",
    "Keep the gate pending on any change to the base, head, diff or acceptance criteria, including after a verification-only base merge.",
    "Reconcile the result and obtain a fresh authorized review of the changed target within the round limit.",
    "Acceptance at the limit cannot replace this comparison or supply missing evidence.",
  ]);
  checkContract(read("docs/agent-work/change-delivery.md"), [
    "| Direct review and trials | 4 rounds including failures | None |",
    "For direct review and qualification trials, follow the [Ready gate](./independent-review.md#ready-gate) without exception.",
  ]);
  checkContract(read("docs/agent-work/branches.md"), [
    "For direct review and qualification trials, MUST apply the [Ready gate](./independent-review.md#ready-gate) to every base update, including a clean merge.",
    "The verification-only exception below applies only to other routes.",
  ]);
});
