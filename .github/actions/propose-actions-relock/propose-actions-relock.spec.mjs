import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, it } from "node:test";
import {
  ROOT,
  callsTo,
  inlinedExpressions,
  inputProblems,
  listEnv,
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
      text.split("inputs.github-token").length - 1,
      1,
      "inputs.github-token must appear exactly once",
    );
    assert.deepEqual(
      { ...propose.env },
      { GH_TOKEN: "${{ inputs.github-token }}" },
    );
    assert.ok(!text.includes("secrets."), "the composite references a secret");
    assert.ok(
      !text.includes("github.token"),
      "the composite uses the job token",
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
