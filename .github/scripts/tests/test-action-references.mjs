import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import {
  DOCUMENTED_FULL_TAGS,
  checkActionReferences,
} from "../action-references.mjs";

const repository = join(
  dirname(fileURLToPath(import.meta.url)),
  "..",
  "..",
  "..",
);
const scratch = mkdtempSync(join(tmpdir(), "action-references-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const SHA = "a".repeat(40);
const [DOCUMENTED_TAG] = DOCUMENTED_FULL_TAGS;

// a scratch repository with one workflow whose job has the given steps, and a
// composite action named `local` for `$/` references to name.
let count = 0;
function tree({ jobUses, steps = [], compositeSteps = [] }) {
  count += 1;
  const root = join(scratch, `tree-${count}`);
  const write = (path, text) => {
    mkdirSync(dirname(join(root, path)), { recursive: true });
    writeFileSync(join(root, path), text);
  };
  const stepLines = steps
    .map((uses) => `      - name: Step\n        uses: ${uses}\n`)
    .join("");
  write(
    ".github/workflows/ci.yaml",
    "name: CI\njobs:\n" +
      (jobUses
        ? `  called:\n    uses: ${jobUses}\n`
        : `  build:\n    runs-on: ubuntu-latest\n    steps:\n${stepLines}`),
  );
  write(
    ".github/actions/local/action.yml",
    "name: Local\ndescription: A composite action\nruns:\n  using: composite\n  steps:\n" +
      (compositeSteps.length > 0
        ? compositeSteps
            .map((uses) => `    - name: Step\n      uses: ${uses}\n`)
            .join("")
        : "    - name: Step\n      run: echo hi\n      shell: bash\n"),
  );
  return root;
}

const problemsOf = (options) => checkActionReferences(tree(options));

test("this repository's workflows and composite actions follow the rule", () => {
  assert.deepEqual(checkActionReferences(repository), []);
});

test("major tags, the documented full tag, $/, local and remote workflow calls and docker:// pass", () => {
  assert.deepEqual(
    problemsOf({
      steps: [
        "actions/checkout@v7",
        "owner/action/sub/path@v12",
        DOCUMENTED_TAG,
        "$/.github/actions/local",
        `docker://alpine@sha256:${"b".repeat(64)}`,
      ],
      compositeSteps: ["actions/checkout@v7", "$/.github/actions/local"],
    }),
    [],
  );
  assert.deepEqual(
    problemsOf({ jobUses: "./.github/workflows/build.yaml" }),
    [],
  );
  assert.deepEqual(
    problemsOf({ jobUses: `owner/repo/.github/workflows/build.yaml@${SHA}` }),
    [],
  );
});

test("a commit SHA in a step is refused", () => {
  const [problem, ...rest] = problemsOf({ steps: [`owner/action@${SHA}`] });
  assert.equal(rest.length, 0);
  assert.match(problem, /ci\.yaml: job build, step 1: .*commit SHA/);
});

test("a commit SHA in a composite action's step is refused", () => {
  const [problem, ...rest] = problemsOf({
    compositeSteps: [`owner/action@${SHA}`],
  });
  assert.equal(rest.length, 0);
  assert.match(problem, /actions\/local\/action\.yml: step 1: .*commit SHA/);
});

test("a ./.github/actions/ reference in a step is refused", () => {
  const [problem, ...rest] = problemsOf({
    steps: ["./.github/actions/local"],
  });
  assert.equal(rest.length, 0);
  assert.match(problem, /\$\/\.github\/actions\/<name>/);
});

test("an undocumented full tag, a branch and another verify tag are refused", () => {
  for (const uses of [
    "owner/action@v1.2.3",
    "owner/action@main",
    "owner/action@v1-beta",
    "github/gh-actions-lock@verify/v0.0.0",
    DOCUMENTED_TAG.replace("@verify/", "@"),
  ]) {
    const [problem, ...rest] = problemsOf({ steps: [uses] });
    assert.equal(rest.length, 0, uses);
    assert.match(problem, /major tag/, uses);
  }
});

test("a $/ reference to a missing or malformed composite action is refused", () => {
  assert.match(
    problemsOf({ steps: ["$/.github/actions/other"] })[0],
    /has no action\.yml/,
  );
  assert.match(
    problemsOf({ steps: ["$/.github/workflows/ci.yaml"] })[0],
    /\$\/ reference other than/,
  );
});

test("a docker:// image without its digest is refused", () => {
  for (const uses of ["docker://alpine:3.21", "docker://alpine"]) {
    const [problem, ...rest] = problemsOf({ steps: [uses] });
    assert.equal(rest.length, 0, uses);
    assert.match(problem, /without its @sha256: digest/, uses);
  }
});

test("a job's call of a workflow of another repository needs a commit SHA", () => {
  assert.match(
    problemsOf({ jobUses: "owner/repo/.github/workflows/build.yaml@v1" })[0],
    /full commit SHA/,
  );
  assert.match(
    problemsOf({ jobUses: "./.github/actions/local" })[0],
    /local reference other than/,
  );
});

test("the command fails on a SHA with its message and passes on this repository", () => {
  const script = join(
    repository,
    ".github/scripts/check-action-references.mjs",
  );
  const failing = spawnSync(
    "node",
    [script, tree({ steps: [`owner/action@${SHA}`] })],
    { encoding: "utf8" },
  );
  assert.equal(failing.status, 1);
  assert.match(failing.stderr, /FAIL: .*ci\.yaml: job build, step 1/);
  const passing = spawnSync("node", [script], { encoding: "utf8" });
  assert.equal(passing.status, 0, passing.stderr);
});
