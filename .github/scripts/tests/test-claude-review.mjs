import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { test } from "node:test";
import { readWorkflow } from "../workflow-reader.mjs";

const workflow = readWorkflow(".github/workflows/claude-review.yaml");
const job = workflow.jobs.review;
const [isolation, checkout, verify, action] = job.steps;

test("only trusted PR requests can start or cancel a review", () => {
  assert.deepEqual(Object.keys(workflow.on), ["issue_comment"]);
  assert.deepEqual(workflow.on.issue_comment.types, ["created"]);
  assert.equal(workflow.concurrency, undefined);
  assert.deepEqual(
    { ...job.concurrency },
    {
      group: "claude-review-${{ github.event.issue.number }}",
      "cancel-in-progress": "true",
    },
  );
  assert.equal(
    job.if.replace(/\s+/g, " "),
    "github.event.issue.pull_request && contains(github.event.comment.body, '@claude review') && " +
      "(github.event.comment.author_association == 'OWNER' || github.event.comment.author_association == 'MEMBER' || " +
      "github.event.comment.author_association == 'COLLABORATOR' || " +
      "(github.event.comment.user.login == 'claude[bot]' && !contains(github.event.comment.body, '## ')))",
  );
});

test("the hosted job isolates subprocesses and uses the Claude App", () => {
  assert.deepEqual({ ...workflow.permissions }, { contents: "read" });
  assert.deepEqual(
    { ...job.permissions },
    { contents: "read", "id-token": "write" },
  );
  assert.equal(job["runs-on"], "ubuntu-latest");
  assert.equal(job["timeout-minutes"], "30");
  assert.equal(job.env.CLAUDE_CODE_SUBPROCESS_ENV_SCRUB, "1");
  assert.match(isolation.run, /apt-get install .*bubblewrap socat/);
  assert.match(
    isolation.run,
    /sysctl -w kernel.apparmor_restrict_unprivileged_userns=0/,
  );
  assert.equal(action.with.github_token, undefined);
  assert.equal(action.with.allowed_bots, "claude[bot]");
  assert.equal(
    action.with.claude_code_oauth_token,
    "${{ secrets.CLAUDE_CODE_OAUTH_TOKEN }}",
  );
});

test("the checkout, PR target and restored configuration must agree", () => {
  assert.equal(
    job.env.REVIEW_BRANCH,
    "${{ github.event.repository.default_branch }}",
  );
  assert.equal(checkout.uses, "actions/checkout@v7");
  assert.deepEqual(
    { ...checkout.with },
    {
      ref: "refs/heads/${{ env.REVIEW_BRANCH }}",
      "persist-credentials": "false",
    },
  );
  assert.equal(action.with.base_branch, "${{ env.REVIEW_BRANCH }}");
  assert.equal(verify.env.PR_NUMBER, "${{ github.event.issue.number }}");
  assert.equal(verify.env.CHECKOUT_SHA, "${{ steps.checkout.outputs.commit }}");
  assert.equal(verify.if, undefined);
  assert.equal(verify["continue-on-error"], undefined);

  const commit = "a".repeat(40);
  function check(ref, sha) {
    const pr = { number: 1, base: { ref, sha }, head: { sha: "b".repeat(40) } };
    return spawnSync(
      "bash",
      ["--norc", "--noprofile", "-c", "curl() { cat; }\n" + verify.run],
      {
        env: {
          PATH: process.env.PATH,
          GITHUB_API_URL: "https://example.invalid",
          GITHUB_REPOSITORY: "owner/repo",
          PR_NUMBER: "1",
          REVIEW_BRANCH: "main",
          CHECKOUT_SHA: commit,
        },
        input: JSON.stringify(pr),
        encoding: "utf8",
      },
    );
  }
  const trusted = check("main", commit);
  assert.equal(trusted.status, 0, trusted.stderr);
  for (const rejected of [
    check("other", commit),
    check("main", "c".repeat(40)),
  ]) {
    assert.notEqual(rejected.status, 0);
    assert.match(rejected.stderr, /Cannot verify the PR/);
  }
});

test("one synchronous plugin review with comments and restricted tools", () => {
  assert.equal(job.steps.length, 4);
  assert.equal(action.uses, "anthropics/claude-code-action@v1.0.298");
  const { plugin_marketplaces, plugins, prompt, claude_args } = action.with;
  assert.equal(
    plugin_marketplaces,
    "https://github.com/anthropics/claude-code.git",
  );
  assert.equal(plugins, "code-review@claude-code-plugins");
  assert.equal(
    prompt,
    "/code-review:code-review https://github.com/${{ github.repository }}/pull/${{ github.event.issue.number }} --comment",
  );
  assert.doesNotMatch(claude_args, /--effort/);
  assert.match(claude_args, /--max-turns 200$/);
  assert.match(claude_args, /--append-system-prompt "[^"]*synchronously/);
  assert.equal(
    claude_args.match(/--allowedTools "([^"]+)"/)?.[1],
    "mcp__github_inline_comment__create_inline_comment,Read,Grep,Glob,Bash(gh pr view:*),Bash(gh pr diff:*),Bash(gh pr comment:*)",
  );
  const denied = claude_args
    .match(/--disallowedTools "([^"]+)"/)?.[1]
    .split(",");
  for (const tool of [
    "Task",
    "Agent",
    "WebFetch",
    "WebSearch",
    "Read(./.git/**)",
    "Read(//proc/**)",
    "Bash(git:*)",
    "Bash(gh pr comment *--body-file*)",
    "Bash(gh pr comment -F*)",
    "Bash(gh pr comment * -F*)",
    "Bash(gh pr comment *--attach*)",
    "Bash(gh issue view:*)",
    "Bash(gh issue list:*)",
    "Bash(gh search:*)",
    "Bash(gh pr list:*)",
  ])
    assert.ok(denied.includes(tool), tool);
});
