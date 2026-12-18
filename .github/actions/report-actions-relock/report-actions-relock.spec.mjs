import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, it } from "node:test";
import {
  ROOT,
  callsTo,
  inlinedExpressions,
  inputProblems,
  JOB_TOKEN,
  SECRETS_CONTEXT,
  listEnv,
  mentions,
  parseBashRun,
  readAction,
  step,
} from "../relock-actions-lock/relock-spec-support.mjs";

// guards the report-actions-relock composite: it downloads the artifact that the
// relock-actions-lock composite uploads, only when something changed, and runs one
// script with the job's `github.token`, which appears once, in that step's `env`.
// it has no input for a token. it uses only a first-party action besides that
// script. it also pins the environment of its script step against that script's own
// `--list-env`, and that the workflow that calls it passes only inputs it declares
// and every required one.
const NAME = "report-actions-relock";
const REPORT_SCRIPT = `.github/actions/${NAME}/report-actions-relock.sh`;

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
  const report = step(action, "Report Moved Action Refs");

  it("downloads the artifact that the relock composite uploads, only when something changed", () => {
    assert.deepEqual(
      action.runs.steps.map((candidate) => candidate.name),
      ["Download Relock Result", "Report Moved Action Refs"],
    );
    // no artifact exists when nothing changed, so the composite downloads it only then
    assert.equal(download.if, "inputs.changed == 'true'");
    assert.match(download.uses, /^actions\/download-artifact@v\d+$/);
    assert.equal(download.with.name, upload.with.name);
    assert.equal(download.with.path, parseBashRun(report.run).argument);
  });

  it("runs only a first-party action and one script, under bash", () => {
    const used = action.runs.steps.flatMap((candidate) =>
      candidate.uses === undefined ? [] : [candidate.uses],
    );
    assert.equal(used.length, 1);
    assert.match(used[0], /^actions\/download-artifact@v\d+$/);
    assert.equal(report.shell, "bash");
    assert.equal(
      parseBashRun(report.run).path,
      '"$GITHUB_ACTION_PATH/report-actions-relock.sh"',
    );
  });

  it("has no token input and gives the job token to the report script and to nothing else", () => {
    assert.ok(
      !Object.keys(action.inputs).some((input) => /token|secret/i.test(input)),
      "a token or secret input",
    );
    assert.equal(
      mentions(text, JOB_TOKEN),
      1,
      "github.token must be read exactly once",
    );
    assert.equal(report.env.GH_TOKEN, "${{ github.token }}");
    assert.equal(
      mentions(text, SECRETS_CONTEXT),
      0,
      "the composite reads secrets",
    );
  });

  it("counts a read of the job token however it is spelled", () => {
    for (const spelling of [
      "${{ github.token }}",
      "${{ GitHub.Token }}",
      "${{ github['token'] }}",
      '${{ GITHUB[ "TOKEN" ] }}',
    ])
      assert.equal(mentions(spelling, JOB_TOKEN), 1, spelling);
    assert.equal(mentions("${{ github.repository }}", JOB_TOKEN), 0);
  });

  it("declares every variable that the report script reads, and maps each input into one", () => {
    assert.deepEqual(Object.keys(action.inputs), [
      "changed",
      "propose-result",
      "propose-outcome",
      "propose-pull-request",
      "assignee",
    ]);
    assert.equal(action.inputs.changed.required, "true");
    assert.deepEqual(
      Object.keys(report.env).sort(),
      listEnv(REPORT_SCRIPT).sort(),
    );
    for (const input of Object.keys(action.inputs)) {
      assert.equal(
        report.env[input.toUpperCase().replaceAll("-", "_")],
        `\${{ inputs.${input} }}`,
        `the env does not map the input ${input} to its variable`,
      );
    }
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
