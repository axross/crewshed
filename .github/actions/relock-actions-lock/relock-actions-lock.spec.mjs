import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, it } from "node:test";
import { isDeepStrictEqual } from "node:util";
import { DOCUMENTED_FULL_TAGS } from "../../scripts/action-references.mjs";
import {
  ROOT,
  callsTo,
  inlinedExpressions,
  inputProblems,
  listEnv,
  parseBashRun,
  readAction,
  step,
} from "./relock-spec-support.mjs";

// guards the relock-actions-lock composite: it relocks with the locked
// `github/gh-actions-lock` verify action, collects the result and uploads the
// relocked lockfile as the artifact that the propose and report composites read. it
// takes no input and holds no secret and no write token (the verify action reads
// with the job's read-only token). it also pins the environment of its script step
// against that script's own `--list-env`, and that the workflow that calls it passes
// only inputs it declares.
const NAME = "relock-actions-lock";
const COLLECT_SCRIPT = `.github/actions/${NAME}/collect-actions-relock.sh`;
const SECRET = "ACTIONS_RELOCK_GITHUB_TOKEN";
const RELOCK_ARGS = "--relock --no-onboard --no-narrow";

// the whole relock step must be exactly the locked verify action with its arguments:
// a `continue-on-error`, an `env` or an `if` would let a failed relock pass, and
// the report job would then close an open drift issue.
export function relockStepProblems(candidate) {
  const problems = [];
  if (!DOCUMENTED_FULL_TAGS.has(candidate.uses))
    problems.push(`${candidate.uses} is not a documented full tag`);
  const expected = {
    name: "Relock Workflow Dependencies",
    uses: candidate.uses,
    with: { args: RELOCK_ARGS },
  };
  if (
    !isDeepStrictEqual({ ...candidate, with: { ...candidate.with } }, expected)
  )
    problems.push(
      `the step is not exactly ${JSON.stringify(expected)}: it is ${JSON.stringify(candidate)}`,
    );
  return problems;
}

// the names of the steps that let a failure pass.
export function swallowedFailures(action) {
  return action.runs.steps
    .filter((candidate) => candidate["continue-on-error"] !== undefined)
    .map((candidate) => candidate.name);
}

describe(NAME, () => {
  const text = readFileSync(
    join(ROOT, `.github/actions/${NAME}/action.yml`),
    "utf8",
  );
  const action = readAction(NAME);
  const collect = step(action, "Collect Relock Result");
  const upload = step(action, "Upload Relock Result");

  it("relocks with the locked verify action, with no onboarding and no narrowing", () => {
    assert.deepEqual(
      action.runs.steps.map((candidate) => candidate.name),
      [
        "Relock Workflow Dependencies",
        "Collect Relock Result",
        "Upload Relock Result",
      ],
    );
    const [relock] = action.runs.steps;
    assert.match(relock.uses, /^github\/gh-actions-lock@/);
    assert.deepEqual(relockStepProblems(relock), []);
  });

  it("lets no step swallow a failure, and refuses a relock step that does", () => {
    assert.deepEqual(swallowedFailures(action), []);
    const [relock] = action.runs.steps;
    for (const extra of [
      { "continue-on-error": "true" },
      { env: { X: "1" } },
      { if: "always()" },
    ])
      assert.notDeepEqual(relockStepProblems({ ...relock, ...extra }), []);
    assert.notDeepEqual(
      relockStepProblems({ ...relock, with: { args: "--verify" } }),
      [],
    );
    assert.notDeepEqual(
      relockStepProblems({ ...relock, uses: "github/gh-actions-lock@v1" }),
      [],
    );
    assert.deepEqual(
      swallowedFailures({
        runs: {
          steps: [{ name: "A", "continue-on-error": "true" }, { name: "B" }],
        },
      }),
      ["A"],
    );
  });

  it("takes no input and contains no secret and no token", () => {
    assert.equal(action.inputs, undefined);
    assert.ok(!text.includes("secrets."), "the composite references a secret");
    assert.ok(
      !text.includes("github.token"),
      "the composite passes the job token to a step",
    );
    assert.ok(!text.includes(SECRET));
  });

  it("hands the relocked lockfile over as one artifact, only when something changed, and outputs whether it did", () => {
    assert.equal(collect.id, "collect");
    assert.equal(
      parseBashRun(collect.run).path,
      '"$GITHUB_ACTION_PATH/collect-actions-relock.sh"',
    );
    assert.equal(upload.if, "steps.collect.outputs.changed == 'true'");
    assert.match(upload.uses, /^actions\/upload-artifact@v\d+$/);
    assert.equal(upload.with.name, "actions-relock");
    assert.equal(upload.with.path, parseBashRun(collect.run).argument);
    assert.equal(upload.with["if-no-files-found"], "error");
    // a re-run of the jobs after a failed propose uploads under the same name again
    assert.equal(upload.with.overwrite, "true");
    assert.deepEqual(Object.keys(action.outputs), ["changed"]);
    assert.equal(
      action.outputs.changed.value,
      "${{ steps.collect.outputs.changed }}",
    );
  });

  it("declares every variable that the collect script reads, and runs it under bash", () => {
    assert.equal(collect.shell, "bash");
    assert.deepEqual(
      Object.keys(collect.env ?? {}).sort(),
      listEnv(COLLECT_SCRIPT).sort(),
    );
  });

  it("puts every input in env, never in a run line", () => {
    assert.deepEqual(inlinedExpressions(action), []);
  });

  it("is called by a workflow that passes only declared inputs and every required one", () => {
    const callers = callsTo(NAME);
    assert.ok(callers.length > 0, `no step names ${NAME}`);
    assert.deepEqual(inputProblems(callers, action.inputs), []);
  });
});
