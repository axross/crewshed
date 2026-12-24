// shared by the specs of the relock composite actions and of the relock workflow,
// and by the Claude review workflow test for its job token checks. it reads YAML
// with this repository's own reader and adds no dependency. a pull request can
// edit these specs, so they flag an accidental change only.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { collectReferences } from "../../scripts/action-references.mjs";
import { readWorkflow } from "../../scripts/workflow-reader.mjs";

export const ROOT = join(
  dirname(fileURLToPath(import.meta.url)),
  "..",
  "..",
  "..",
);

export function readAction(name) {
  return readWorkflow(join(ROOT, `.github/actions/${name}/action.yml`));
}

// the one step of a composite action with the given name.
export function step(action, name) {
  const matches = action.runs.steps.filter(
    (candidate) => candidate.name === name,
  );
  assert.equal(matches.length, 1, `expected exactly one step named "${name}"`);
  return matches[0];
}

// the script path and its one argument of a step's `run:`, which must be a single
// `bash <path> <directory>` line.
export function parseBashRun(run) {
  assert.equal(typeof run, "string");
  const words = run.trim().split(/\s+/);
  assert.equal(
    words.length,
    3,
    `run is not "bash <script> <directory>": ${run}`,
  );
  assert.equal(words[0], "bash");
  return { path: words[1], argument: words[2] };
}

// the variable names that a script reads from the workflow, as its own --list-env prints them.
export function listEnv(path) {
  const result = spawnSync("bash", [join(ROOT, path), "--list-env"], {
    encoding: "utf8",
  });
  assert.equal(result.status, 0, result.stderr);
  return result.stdout.split("\n").filter(Boolean);
}

// every step of a workflow that names the composite action `name`.
export function callsTo(name) {
  return collectReferences(ROOT).filter(
    (reference) =>
      reference.level === "step" &&
      reference.uses === `$/.github/actions/${name}`,
  );
}

// actionlint does not check the inputs of a `$/` step, so this is the check that a
// caller passes only inputs the action declares, and every required one.
export function inputProblems(references, declared = {}) {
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

// the contexts a composite action may read, spelled the ways the runner accepts:
// context names and property names are case-insensitive, and a property may be
// written in brackets. each pattern is global, so `mentions` counts every use.
export const SECRETS_CONTEXT = /\bsecrets\b/gi;
export const INPUT_TOKEN =
  /\binputs\s*(?:\.\s*github-token\b|\[\s*['"]github-token['"]\s*\])/gi;
export const JOB_TOKEN =
  /\bgithub\s*(?:\.\s*token\b|\[\s*['"]token['"]\s*\])/gi;

export function mentions(text, pattern) {
  return (text.match(pattern) ?? []).length;
}

// the names of the steps of a composite action that let a failure pass.
export function swallowedFailures(action) {
  return action.runs.steps
    .filter((candidate) => candidate["continue-on-error"] !== undefined)
    .map((candidate) => candidate.name);
}

// no `run:` line of the action holds an expression: an input reaches a script only through `env`.
export function inlinedExpressions(action) {
  return action.runs.steps
    .filter((candidate) => candidate.run?.includes("${{"))
    .map((candidate) => candidate.name);
}
