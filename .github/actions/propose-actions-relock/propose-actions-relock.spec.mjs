import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, it } from "node:test";
import {
  ROOT,
  callsTo,
  inlinedExpressions,
  inputProblems,
  INPUT_TOKEN,
  JOB_TOKEN,
  SECRETS_CONTEXT,
  listEnv,
  mentions,
  parseBashRun,
  readAction,
  step,
} from "../relock-actions-lock/relock-spec-support.mjs";

// guards the propose-actions-relock composite: it downloads the artifact that the
// relock-actions-lock composite uploads and runs one script with the optional
// `github-token` input, which reaches the script step's `GH_TOKEN` and nothing
// else. it uses only a first-party action besides that script. it also pins the
// environment of its script step against that script's own `--list-env`, its
// outputs, and that the workflow that calls it passes only inputs it declares.
const NAME = "propose-actions-relock";
const PROPOSE_SCRIPT = `.github/actions/${NAME}/propose-actions-relock.sh`;

describe(NAME, () => {
  const text = readFileSync(
    join(ROOT, `.github/actions/${NAME}/action.yml`),
    "utf8",
  );
  const action = readAction(NAME);
  const upload = step(
    readAction("relock-actions-lock"),
    "Upload Relock Result",
  );
  const download = step(action, "Download Relock Result");
  const propose = step(action, "Propose Relock Pull Request");

  it("downloads the artifact that the relock composite uploads, into the directory the script reads", () => {
    assert.deepEqual(
      action.runs.steps.map((candidate) => candidate.name),
      ["Download Relock Result", "Propose Relock Pull Request"],
    );
    assert.match(download.uses, /^actions\/download-artifact@v\d+$/);
    assert.equal(download.with.name, upload.with.name);
    assert.equal(download.with.path, parseBashRun(propose.run).argument);
  });

  it("runs only a first-party action and one script, under bash", () => {
    const used = action.runs.steps.flatMap((candidate) =>
      candidate.uses === undefined ? [] : [candidate.uses],
    );
    assert.equal(used.length, 1);
    assert.match(used[0], /^actions\/download-artifact@v\d+$/);
    assert.equal(propose.shell, "bash");
    assert.equal(
      parseBashRun(propose.run).path,
      '"$GITHUB_ACTION_PATH/propose-actions-relock.sh"',
    );
  });

  it("gives the optional github-token input to the propose script and to nothing else", () => {
    assert.equal(
      action.inputs["github-token"].required,
      "false",
      "the token is optional: without it the script prints a notice",
    );
    assert.equal(
      mentions(text, INPUT_TOKEN),
      1,
      "inputs.github-token must be read exactly once",
    );
    assert.deepEqual(
      { ...propose.env },
      { GH_TOKEN: "${{ inputs.github-token }}" },
    );
    assert.equal(
      mentions(text, SECRETS_CONTEXT),
      0,
      "the composite reads secrets",
    );
    assert.equal(
      mentions(text, JOB_TOKEN),
      0,
      "the composite uses the job token",
    );
  });

  it("counts a read of the token however it is spelled", () => {
    for (const spelling of [
      "${{ inputs.github-token }}",
      "${{ Inputs.GitHub-Token }}",
      "${{ INPUTS['github-token'] }}",
      '${{ inputs[ "GITHUB-TOKEN" ] }}',
    ])
      assert.equal(mentions(spelling, INPUT_TOKEN), 1, spelling);
    assert.equal(mentions("${{ inputs.other }}", INPUT_TOKEN), 0);
    assert.equal(
      mentions("${{ Secrets.X }} ${{ SECRETS['y'] }}", SECRETS_CONTEXT),
      2,
    );
  });

  it("outputs what the propose step records, and the step is identified for them", () => {
    assert.equal(propose.id, "propose");
    assert.deepEqual(
      Object.fromEntries(
        Object.entries(action.outputs).map(([key, output]) => [
          key,
          output.value,
        ]),
      ),
      {
        outcome: "${{ steps.propose.outputs.outcome }}",
        "pull-request": "${{ steps.propose.outputs.pull-request }}",
      },
    );
  });

  it("declares every variable that the propose script reads from the workflow", () => {
    assert.deepEqual(
      Object.keys(propose.env ?? {}).sort(),
      listEnv(PROPOSE_SCRIPT).sort(),
    );
  });

  it("names the default proposal branch in the form this repository's branch rules allow", () => {
    assert.match(
      readFileSync(join(ROOT, PROPOSE_SCRIPT), "utf8"),
      /^default_proposal_branch=noissue-actions-relock$/m,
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
