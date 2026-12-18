import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, it } from "node:test";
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
    assert.ok(DOCUMENTED_FULL_TAGS.has(relock.uses), relock.uses);
    assert.match(relock.uses, /^github\/gh-actions-lock@/);
    assert.deepEqual(
      { ...relock.with },
      { args: "--relock --no-onboard --no-narrow" },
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
