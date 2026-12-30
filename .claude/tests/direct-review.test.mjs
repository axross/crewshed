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
    "Verify posting authority for the repository, PR, head and round.",
    "Ordinary delivery grants never cover trials.",
    "Designate one driver and host before dispatch, including when implementation and PR opening are split.",
    "Only the session implementing the change or opening the PR may launch the reviewer on its own host.",
    "No successor may launch a trial or a direct review round.",
    "Number rounds consecutively from one. Count failures and stop at four.",
    "Assign one fresh independent non-author reviewer. No fork, resume or reuse.",
    "Exclude the author's conversation, conclusions and earlier findings.",
    "On Claude Code, use a separate worktree for the reviewer.",
    "On Codex, read the immutable PR revision without changing the author checkout.",
    "Stop on missing authority, access or isolation. Stop on an unresolved decision or a changed target.",
    "Put every anchorable finding inline and label each finding Important or Nit.",
    "Begin the summary and every inline body with `<!-- ai-agent -->`.",
    "Follow the summary marker with the Important and Nit counts, including zeroes.",
    "Include the round number, round token and reviewed commit.",
    "Explain each unanchored finding and why it lacks an anchor.",
    "Identify each coverage gap, why the item went unchecked and whether it was reachable.",
    "Only complete coverage with zero findings counts as clean.",
    "Retain the exact intended summary, inline bodies and anchors before submission.",
    "Recheck the base, head, diff and criteria. Stop on any mismatch or pending outcome.",
    "The reviewer submits one advisory `COMMENT` review itself.",
    "Open the actual review on the PR. Compare GitHub's record with both the assignment and the private return.",
    "Verify one submitted `COMMENTED` review for the round. Check the author, markers, round number and token.",
    "Compare the base, head, diff and acceptance criteria with the current PR and the material actually read.",
    "Compare the exact summary, inline texts and positions, including every anchor.",
    "Check the counts against the findings and the reported coverage against the required scope.",
    "Keep completion pending on any mismatch or unverifiable result.",
    "A changed base, diff or criteria at the same head blocks completion.",
    "A wrong inline position, a missing private return or duplicate reviews also block completion.",
    "Keep the PR in draft.",
    "Reconcile the PR and private return before retrying.",
    "Never repost an unknown outcome.",
    "The driver never posts for the reviewer, substitutes a provider or falls back to a trigger comment.",
    "After confirmed failure requiring reassessment or a fix batch, use the next authorized numbered round with a fresh reviewer.",
    "Stop at four, including failures.",
  ]);
});
