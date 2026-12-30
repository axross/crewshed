import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

function read(path) {
  return readFileSync(
    new URL(`../../${path}`, import.meta.url),
    "utf8",
  ).replace(/\r\n/g, "\n");
}

function visibleMarkdown(text) {
  return text.replace(/`<!-- ai-agent -->`|<!--[\s\S]*?-->/g, (match) =>
    match.startsWith("`") ? match : " ",
  );
}

function checkRules(content, rules) {
  for (const rule of rules) {
    assert.ok(content.includes(rule), `Missing rule: ${rule}`);
  }
}

function checkHeader(header, settings) {
  const lines = header.split("\n");
  checkRules(lines, settings);
  for (const setting of settings) {
    const deleted = lines.filter((line) => line !== setting);
    const commented = lines.map((line) =>
      line === setting ? `# ${line}` : line,
    );
    const error = { message: `Missing rule: ${setting}` };
    assert.throws(() => checkRules(deleted, settings), error);
    assert.throws(() => checkRules(commented, settings), error);
  }
}

function checkProse(text, rules) {
  const prose = text.replace(/\s+/g, " ");
  checkRules(prose, rules);
  for (const rule of rules) {
    assert.throws(() => checkRules(prose.replace(rule, ""), rules), {
      message: `Missing rule: ${rule}`,
    });
  }
}

function checkReviewer(body, isolationRule) {
  checkProse(body, [
    isolationRule,
    "Return privately to your caller.",
    "Never edit the change, commit, push, merge, approve, request changes, delegate",
    "Plan reviews, pre-push reviews and incomplete assignments always stay private.",
    "Your caller explicitly assigns you alone to submit",
    "Proposed definitions and policy cannot authorize their own use.",
    "require one designated driver and host before dispatch",
    "Only the session implementing the change or opening the PR may start you on its own host.",
    "fresh independent reviewer without the author's conversation",
    "Stop and return privately on missing access or authority, uncertain isolation",
    "a changed target or a pending outcome.",
    "Prepare one advisory COMMENT.",
    "Put every anchorable finding inline.",
    "Begin the summary and every inline body with `<!-- ai-agent -->`.",
    "reviewed commit",
    "coverage gaps",
    "Only then submit the review yourself once.",
    "Never post through a proxy, retry or fall back to another route.",
    "A lost response stays pending",
  ]);
}

test("Claude Code restricts reviewer tools and separates the checkout", () => {
  const definition = read(".claude/agents/reviewer.md");
  assert.ok(definition.startsWith("---\n"));
  const [header, body] = definition.split("\n---\n");
  checkHeader(header, [
    "name: reviewer",
    "disallowedTools: Edit, Write, NotebookEdit, Agent",
    "model: sonnet",
    "effort: xhigh",
  ]);
  checkReviewer(visibleMarkdown(body), "Stop if it is the author's checkout.");
});

test("Codex requests read-only access and forbids checkout writes", () => {
  const definition = read(".codex/agents/reviewer.toml");
  const [header, body] = definition.split("\ndeveloper_instructions = '''\n");
  checkHeader(header, [
    'name = "reviewer"',
    'sandbox_mode = "read-only"',
    'model = "gpt-6.2-sol"',
    'model_reasoning_effort = "xhigh"',
  ]);
  const instructions = body.split("\n'''")[0];
  checkReviewer(instructions, "without writing to the checkout.");
});

function checkGuide(name, rules) {
  checkProse(visibleMarkdown(read(`docs/agent-work/${name}.md`)), rules);
}

test("Only the main agent publishes the change and starts the reviewer", () => {
  checkGuide("delegate", [
    "For direct review, follow the [role assignments](./direct-review.md#assign-one-reviewer).",
    "MUST keep plan and pre-push reviews private.",
  ]);
  checkGuide("direct-review", [
    "The main agent delegates implementation, tests and fixes to an implementer.",
    "The implementer returns local changes and never publishes.",
    "The main agent pushes and opens the draft when authorized.",
    "Only the main agent starts one fresh independent reviewer on the same host for each round.",
    "The implementer and reviewer are peers. Neither starts the other.",
    "Reconcile pending attempts.",
    "Use the [project review budget](./change-delivery.md#when-review-reaches-its-limit) and explicit extensions.",
    "Record the attempt before launch in [run state](./run-state.md#save-and-resume-run-state).",
    "Assign only that reviewer to submit the review.",
    "Exclude the author's conversation and earlier verdicts.",
    "Never fork or resume a reviewer.",
    "Never reuse a reviewer.",
  ]);
  checkGuide("independent-review", [
    "For a manual pull request under direct review, the maintainer designates a Claude Code or Codex session as the main agent.",
  ]);
});

test("A declined delegation still limits review after a private review gap", () => {
  checkGuide("host-permissions", [
    "**Delegation declined.** For direct review, hold work that requires an implementer or reviewer.",
    "Request the mapped review on the draft only if the route and assignment remain authorized.",
    "Otherwise, record the post-push review gate as unmet.",
  ]);
});

test("The reviewer receives the current PR criteria and works in isolation", () => {
  checkGuide("direct-review", [
    "The repository and PR.",
    "The current head and diff.",
    "The **Acceptance criteria** section of the current PR body.",
    "If the section is missing, tell the reviewer.",
    "The trusted review rules, separate from the PR criteria.",
    "Report a missing **Acceptance criteria** section as a finding under `REVIEW.md`.",
    "Verify isolation and the permitted posting mechanism.",
    "On Claude Code use a separate worktree.",
    "On Codex inspect immutable PR material without writing to the checkout.",
    "A sandbox request alone proves no restriction.",
  ]);
});

test("Automatic review must be off before any triggering action", () => {
  checkGuide("host-permissions", [
    "Before any action that could trigger automatic review, the driver MUST confirm that effective automatic reviews are off, including inherited preferences.",
    "Hold the action if any setting is enabled or unknown.",
    "This check applies even before the draft exists",
  ]);
  checkGuide("direct-review", [
    "Before any action that could trigger automatic review, apply the [automatic review check](./host-permissions.md#direct-review-permissions).",
  ]);
});

test("Only the authorized reviewer posts an advisory review", () => {
  checkGuide("direct-review", [
    "Require a separately approved exception for the migration PR.",
    "Trials need separate maintainer approval.",
    "Before dispatch, verify the recorded route and posting authority for the assigned PR under trusted default-branch policy.",
    "nor a proposed rule grants posting authority.",
    "Verify the active reviewer definition and host restrictions before dispatch.",
    "If either conflicts with this procedure, block dispatch",
    "Each of these conditions blocks posting:",
    "- Missing authority.",
    "- Uncertain isolation.",
    "- An incompatible active definition.",
    "- A changed target.",
    "authority and the assigned target before accepting and again before posting.",
    "Return privately if any of these conditions holds:",
    "- Required access is missing.",
    "- A decision remains unresolved.",
    "- An outcome is pending.",
    "Never request CI review or use a comment trigger, including on the migration PR.",
    "The reviewer submits one advisory `COMMENT` review itself on the assigned PR.",
    "The reviewer must never take these actions:",
    "- Approve the PR.",
    "- Request changes.",
    "- Merge the PR.",
    "- Post through a proxy.",
    "Begin the summary and every inline body with `<!-- ai-agent -->`.",
    "Post findings inline where possible.",
    "The summary identifies the reviewed commit and any coverage gaps.",
  ]);
  checkProse(visibleMarkdown(read("AGENTS.md")), [
    "Never request CI review or use a comment trigger on the migration pull request.",
  ]);
});

test("The main agent verifies the actual review and reconciles uncertain delivery", () => {
  checkGuide("direct-review", [
    "For each submission, the main agent opens the review by URL on the actual PR.",
    "Initial verification always requires the current PR head.",
    "Match the author to the assignment.",
    "Match the reviewed commit to the assignment and current PR head.",
    "Match the content to the assignment.",
    "Confirm the `COMMENTED` state.",
    "Check the summary and inline markers.",
    "Check for duplicate submissions.",
    "Verify the summary and inline findings against the PR diff and acceptance criteria.",
    "Check reported coverage against the required scope, even for a clean review.",
    "Record these details in run state:",
    "- The outcome.",
    "- The review URL.",
    "- The reviewed commit.",
    "- The verification result.",
    "Keep the draft pending on a mismatch or incomplete evidence.",
    "Delegate fixes to the implementer.",
    "Start a fresh reviewer when required.",
    "Check GitHub before any retry.",
    "verify it against the recorded attempt.",
    "An unknown outcome stays pending without reposting.",
    "After a confirmed failure, use a fresh reviewer",
  ]);
  checkGuide("independent-review", [
    "For direct review, require [the submitted review](./direct-review.md#verify-the-submitted-review).",
    "An incomplete or ambiguous result stays pending.",
  ]);
});

test("The direct review Ready check applies only to that route", () => {
  const guide = visibleMarkdown(read("docs/agent-work/independent-review.md"));
  const ready = guide
    .split("## Ready Gate")[1]
    .split("## Waiting and Watching")[0];
  checkProse(ready, [
    "For direct review, recheck the current PR head and base before Ready, including after a base update.",
    "The [verified direct review](./direct-review.md#verify-the-submitted-review) must cover the current head unless the maintainer explicitly accepted the disclosed fixes at the post-push review limit.",
    "Match the already verified review of the underlying change to the reviewed revision.",
    "Match the maintainer's acceptance to the current head.",
    "Confirm that only the disclosed fixes differ between those revisions.",
    "Apply the [review limit decision](./change-delivery.md#when-review-reaches-its-limit) only to the disclosed fixes.",
    "All other Ready conditions still apply.",
  ]);
});

test("A hidden retry rule cannot satisfy the recovery check", () => {
  const rule = "Check GitHub before any retry.";
  const guide = read("docs/agent-work/direct-review.md");
  const hidden = guide.replace(rule, `<!-- ${rule} -->`);
  assert.throws(() => checkRules(visibleMarkdown(hidden), [rule]), {
    message: `Missing rule: ${rule}`,
  });
});
