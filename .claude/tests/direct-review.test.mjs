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
    "The driver delegates implementation and fixes to an implementer.",
  ]);
  checkGuide("direct-review", [
    "The main agent delegates implementation, tests and fixes to an implementer.",
    "The implementer returns local changes and never publishes.",
    "The main agent pushes and opens the draft when authorized.",
    "Only the main agent starts one fresh independent reviewer on the same host for each round.",
    "Assign only that reviewer to submit the review.",
    "Exclude the author's conversation and earlier verdicts.",
    "Plan and pre-push reviews stay private.",
  ]);
  checkGuide("independent-review", [
    "For a manual pull request under direct review, the maintainer designates a Claude Code or Codex session as the main agent.",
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
    "Before dispatch, verify the recorded route and posting authority for the assigned PR under trusted default-branch policy.",
    "nor a proposed rule grants posting authority.",
    "Verify the active reviewer definition and host restrictions before dispatch.",
    "If either conflicts with this procedure, block dispatch",
    "Missing authority, uncertain isolation, an incompatible active definition or a changed target blocks posting.",
    "authority and the assigned target before accepting and again before posting.",
    "Never request CI review or use a comment trigger, including on the migration PR.",
    "The reviewer submits one advisory `COMMENT` review itself on the assigned PR.",
    "Never approve, request changes, merge or post through a proxy.",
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
    "The main agent opens the submitted review by URL on the actual PR.",
    "Match the author, reviewed commit and content to the assignment.",
    "Confirm the reviewed commit matches the current PR head.",
    "Check the `COMMENTED` state, markers and any duplicate submissions.",
    "Check reported coverage against the required scope, even for a clean review.",
    "Keep the draft pending on a mismatch or incomplete evidence.",
    "Check GitHub before any retry.",
    "verify it against the recorded attempt.",
    "An unknown outcome stays pending without reposting.",
    "After a confirmed failure, use a fresh reviewer",
    "Use the [project review budget](./change-delivery.md#when-review-reaches-its-limit) and explicit extensions.",
  ]);
  checkGuide("independent-review", [
    "For direct review, require [the submitted review](./direct-review.md#verify-the-submitted-review).",
    "An incomplete or ambiguous result stays pending.",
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
