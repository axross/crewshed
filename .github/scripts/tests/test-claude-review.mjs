import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { readWorkflow } from "../workflow-reader.mjs";

const path = ".github/workflows/claude-review.yaml";
const workflow = readWorkflow(path);
const job = workflow.jobs.review;
const [isolation, checkout, verify, action] = job.steps;

const commit = "a".repeat(40);
const jobToken = "job-token";
const curlStub = `curl() {
  printf '%s\\0' "$@" >&3
  cat >&4
  printf '%s' "$PR_JSON"
  return "$CURL_STATUS"
}
`;

function runVerify({
  ref = "main",
  sha = commit,
  token = jobToken,
  curlStatus = 0,
} = {}) {
  const pr = { number: 1, base: { ref, sha }, head: { sha: "b".repeat(40) } };
  const result = spawnSync(
    "bash",
    ["--norc", "--noprofile", "-c", curlStub + verify.run],
    {
      env: {
        PATH: process.env.PATH,
        GITHUB_API_URL: "https://example.invalid",
        GITHUB_REPOSITORY: "owner/repo",
        PR_NUMBER: "1",
        REVIEW_BRANCH: "main",
        CHECKOUT_SHA: commit,
        GH_TOKEN: token,
        PR_JSON: JSON.stringify(pr),
        CURL_STATUS: String(curlStatus),
      },
      stdio: ["ignore", "pipe", "pipe", "pipe", "pipe"],
      encoding: "utf8",
    },
  );
  const [, , , args, input] = result.output;
  return { ...result, args: args.split("\0").slice(0, -1), input };
}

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

  const trusted = runVerify();
  assert.equal(trusted.status, 0, trusted.stderr);
  for (const rejected of [
    runVerify({ ref: "other" }),
    runVerify({ sha: "c".repeat(40) }),
  ]) {
    assert.notEqual(rejected.status, 0);
    assert.match(rejected.stderr, /Cannot verify the PR/);
  }
});

test("the workflow names the job token only in the target verification", () => {
  assert.equal(verify.env.GH_TOKEN, "${{ github.token }}");
  // counted over the whole file, so a run:, a with: or another job counts too.
  // this covers what the file names; actions' own defaults still read the token.
  // the runner accepts either context in any case, dotted or bracketed.
  const source = readFileSync(path, "utf8");
  const count = (pattern) => (source.match(pattern) ?? []).length;
  assert.equal(
    count(/\bgithub\s*(?:\.\s*token\b|\[\s*['"]token['"]\s*\])/gi),
    1,
  );
  assert.equal(
    count(
      /\bsecrets\s*(?:\.\s*github_token\b|\[\s*['"]github_token['"]\s*\])/gi,
    ),
    0,
  );
  // either context passed whole would carry the token too.
  assert.doesNotMatch(source, /\btoJSON\s*\(\s*(?:github|secrets)\s*\)/i);
});

test("the target lookup takes the token on stdin and logs its rate limit", () => {
  const { status, stdout, stderr, args, input } = runVerify();
  assert.equal(status, 0, stderr);
  assert.ok(
    !(stdout + stderr).includes(jobToken),
    "the step printed the token",
  );
  assert.equal(input, `Authorization: Bearer ${jobToken}\n`);
  // curl reads whatever is neither an option nor an option's value as a URL.
  const valued = ["--max-time", "--header", "--write-out"];
  assert.deepEqual(
    args.filter(
      (arg, i) => !arg.startsWith("-") && !valued.includes(args[i - 1]),
    ),
    ["https://example.invalid/repos/owner/repo/pulls/1"],
  );
  assert.equal(args[args.indexOf("--header") + 1], "@-");
  assert.ok(
    args.every((arg) => !arg.includes(jobToken)),
    "the token is a curl argument",
  );
  // the leading %{stderr} keeps the line out of the JSON that jq reads.
  assert.match(
    args[args.indexOf("--write-out") + 1],
    /^%\{stderr\}.*%header\{x-ratelimit-remaining\}.*%header\{x-ratelimit-limit\}/,
  );
});

test("an empty token or a failed request stops the target verification", () => {
  const tokenless = runVerify({ token: "" });
  assert.notEqual(tokenless.status, 0);
  assert.deepEqual(tokenless.args, [], "a request was made without a token");
  // the stub still prints a matching pull request, so only curl's status can
  // fail the step.
  assert.notEqual(runVerify({ curlStatus: 22 }).status, 0);
});

test("the reviewer gets a long diff inline and is told to read all of it", () => {
  const { claude_args, settings } = action.with;
  // --settings can also carry permissions and hooks, so its whole value is held,
  // as the tool list is. the action's settings input is a second way to set them.
  assert.equal(claude_args.match(/--settings/g)?.length, 1);
  assert.equal(
    claude_args.match(/--settings '([^']*)'(?= |$)/)?.[1],
    '{"bashOutputMaxChars":128000}',
  );
  assert.equal(settings, undefined);
  const appended = claude_args.match(/--append-system-prompt "([^"]*)"/)?.[1];
  const readingRules =
    "To read the diff, run gh pr diff as its own command, with no pipe or redirect: " +
    "it returns a diff of up to 128,000 characters whole. " +
    "A longer diff is saved to a file: read that file with one Read call with allow_large set to true, " +
    "and page through it to its last line only if that call fails. " +
    "Nothing needs leaving out, so pass --exclude for the proven skill copy patterns only, " +
    "never for tests or documentation.";
  assert.ok(appended?.includes(readingRules), "the reading rules are missing");
});

test("one synchronous plugin review with comments and restricted tools", () => {
  assert.equal(job.steps.length, 4);
  assert.equal(action.uses, "anthropics/claude-code-action@v1");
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
  assert.match(
    claude_args,
    /--append-system-prompt "[^"]*the full diff, less the skill copies the reviewer procedure lets you leave out,/,
  );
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
