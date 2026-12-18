import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import {
  DOCUMENTED_FULL_TAGS,
  collectReferences,
} from "../action-references.mjs";
import { readWorkflow } from "../workflow-reader.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");
const NAME = "verify-actions-lock";
const USES = `$/.github/actions/${NAME}`;
const action = readWorkflow(join(root, `.github/actions/${NAME}/action.yml`));
const workflow = readWorkflow(
  join(root, ".github/workflows/actions-merge-checks.yaml"),
);
const referencesToIt = collectReferences(root).filter(
  (reference) => reference.uses === USES,
);

// actionlint does not check the inputs of a `$/` step, so this is the check that a
// caller passes only inputs the action declares, and every required one.
function inputProblems(references, declared = {}) {
  const problems = [];
  for (const { file, where, with: given } of references) {
    for (const key of Object.keys(given))
      if (!Object.hasOwn(declared, key))
        problems.push(`${file}: ${where}: passes undeclared input ${key}`);
    for (const [key, input] of Object.entries(declared))
      if (input?.required === "true" && !Object.hasOwn(given, key))
        problems.push(`${file}: ${where}: omits required input ${key}`);
  }
  return problems;
}

test("the action is one step that runs the pinned verify action, with no input", () => {
  assert.equal(action.runs.using, "composite");
  assert.equal(action.runs.steps.length, 1);
  const [step] = action.runs.steps;
  assert.ok(DOCUMENTED_FULL_TAGS.has(step.uses), step.uses);
  assert.match(step.uses, /^github\/gh-actions-lock@/);
  assert.equal(step.with, undefined);
  assert.equal(step.run, undefined);
  assert.equal(step.env, undefined);
  assert.equal(action.inputs, undefined);
});

test("every caller passes only inputs the action declares", () => {
  assert.ok(referencesToIt.length > 0, "no step names the action");
  assert.deepEqual(inputProblems(referencesToIt, action.inputs), []);
});

test("the input check refuses an undeclared and a missing required input", () => {
  const caller = { file: "w.yaml", where: "job j, step 1", with: {} };
  assert.deepEqual(inputProblems([{ ...caller, with: { args: "--verify" } }]), [
    "w.yaml: job j, step 1: passes undeclared input args",
  ]);
  assert.deepEqual(
    inputProblems([{ ...caller, with: { token: "x" } }], {
      token: { required: "false" },
    }),
    [],
  );
  assert.deepEqual(inputProblems([caller], { token: { required: "true" } }), [
    "w.yaml: job j, step 1: omits required input token",
  ]);
});

test("the workflow that calls it runs on a pull request and a push that change workflows or actions", () => {
  const paths = [".github/workflows/**", ".github/actions/**"];
  assert.deepEqual(Object.keys(workflow.on), ["pull_request", "push"]);
  assert.deepEqual(workflow.on.pull_request.paths, paths);
  assert.deepEqual(workflow.on.push.paths, paths);
  assert.deepEqual(workflow.on.push.branches, ["main"]);
});

test("the workflow holds only contents: read, keeps no checkout credential and reads no secret", () => {
  assert.deepEqual({ ...workflow.permissions }, { contents: "read" });
  const jobs = Object.values(workflow.jobs);
  assert.equal(jobs.length, 1);
  const [job] = jobs;
  assert.equal(job.permissions, undefined);
  assert.equal(job["runs-on"], "ubuntu-latest");
  const [checkout, verify, ...rest] = job.steps;
  assert.equal(rest.length, 0);
  assert.match(checkout.uses, /^actions\/checkout@v\d+$/);
  assert.deepEqual({ ...checkout.with }, { "persist-credentials": "false" });
  assert.equal(verify.uses, USES);
  const text = readFileSync(
    join(root, ".github/workflows/actions-merge-checks.yaml"),
    "utf8",
  );
  assert.doesNotMatch(text, /secrets\.|GITHUB_TOKEN|github\.token/);
});

// the one message actionlint 1.7.12 gives for a `$/` step, which it cannot read.
const IGNORED_MESSAGE =
  'specifying action "\\$/\\.github/actions/[a-z0-9-]+" in invalid format because ref is missing';

test("actionlint ignores only that message, in each workflow that has a $/ step", () => {
  const { paths } = readWorkflow(join(root, ".github/actionlint.yaml"));
  const workflowsWithStep = [
    ...new Set(
      collectReferences(root)
        .filter(
          (reference) =>
            reference.level === "step" &&
            reference.uses.startsWith("$/") &&
            reference.file.startsWith(".github/workflows/"),
        )
        .map((reference) => reference.file),
    ),
  ].sort();
  assert.ok(workflowsWithStep.length > 0);
  assert.deepEqual(Object.keys(paths).sort(), workflowsWithStep);
  for (const [file, entry] of Object.entries(paths))
    assert.deepEqual({ ...entry }, { ignore: [IGNORED_MESSAGE] }, file);
});
