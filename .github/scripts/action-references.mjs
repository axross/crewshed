// the rule for how a workflow or composite action names the actions it runs,
// which docs/security/actions-lockfile.md states: the lockfile records the
// commit, so the file names only a major tag.
//
//   - an action in another repository is `owner/repo[/path]@v<digits>`, with the one
//     full tag its vendor documents, which DOCUMENTED_FULL_TAGS names;
//   - an action in this repository is `$/.github/actions/<name>`, the form whose
//     nested actions the lockfile covers, and never `./.github/actions/<name>`;
//   - a job calls a reusable workflow of this repository as
//     `./.github/workflows/<name>.yaml`, which runs from the caller's own commit;
//   - a commit SHA stands only for a reusable workflow of another repository, called
//     by a job, which the lockfile cannot record; a `docker://` image is named by its
//     `@sha256:` digest.
//
// reads the files with workflow-reader.mjs. a pull request can edit this check,
// so it guards against mistakes and is no control against a hostile change.
import { existsSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { readWorkflow } from "./workflow-reader.mjs";

// full tags that are allowed because the vendor documents no other form.
export const DOCUMENTED_FULL_TAGS = new Set([
  "github/gh-actions-lock@verify/v0.5.1",
]);

const MAJOR_TAG = /^[^/@\s]+\/[^/@\s]+(\/[^@\s]+)?@v\d+$/;
const REMOTE_WORKFLOW_SHA =
  /^[^/@\s]+\/[^/@\s]+\/\.github\/workflows\/[^@\s]+\.ya?ml@[0-9a-f]{40}$/;
const DOCKER_DIGEST = /^docker:\/\/[^@\s]+@sha256:[0-9a-f]{64}$/;
const LOCAL_WORKFLOW = /^\.\/\.github\/workflows\/[^/\s]+\.ya?ml$/;
const LOCAL_COMPOSITE = /^\$\/\.github\/actions\/([a-z0-9-]+)$/;

const files = (directory, pattern) =>
  existsSync(directory)
    ? readdirSync(directory)
        .filter((name) => pattern.test(name))
        .sort()
    : [];

const directories = (directory) =>
  existsSync(directory)
    ? readdirSync(directory, { withFileTypes: true })
        .filter((entry) => entry.isDirectory())
        .map((entry) => entry.name)
        .sort()
    : [];

// every `uses:` of the workflows under `root` (a job's, and each step's) and of the
// composite actions' steps, as { file, where, level, uses, with }.
export function collectReferences(root) {
  const references = [];
  const add = (file, where, level, node) => {
    if (typeof node?.uses === "string")
      references.push({
        file,
        where,
        level,
        uses: node.uses,
        with: node.with ?? {},
      });
  };
  for (const name of files(join(root, ".github/workflows"), /\.ya?ml$/)) {
    const file = `.github/workflows/${name}`;
    const workflow = readWorkflow(join(root, file));
    for (const [jobName, job] of Object.entries(workflow.jobs ?? {})) {
      add(file, `job ${jobName}`, "job", job);
      for (const [index, step] of (job.steps ?? []).entries())
        add(file, `job ${jobName}, step ${index + 1}`, "step", step);
    }
  }
  const actions = join(root, ".github/actions");
  for (const directory of directories(actions)) {
    for (const name of files(join(actions, directory), /^action\.ya?ml$/)) {
      const file = `.github/actions/${directory}/${name}`;
      const action = readWorkflow(join(root, file));
      for (const [index, step] of (action.runs?.steps ?? []).entries())
        add(file, `step ${index + 1}`, "step", step);
    }
  }
  return references;
}

// the problem with one reference, or null when it follows the rule.
function referenceProblem(root, { level, uses }) {
  if (uses.startsWith("docker://"))
    return DOCKER_DIGEST.test(uses)
      ? null
      : "names a docker:// image without its @sha256: digest";
  if (uses.startsWith("./")) {
    if (level === "job" && LOCAL_WORKFLOW.test(uses)) return null;
    return level === "step" && uses.startsWith("./.github/actions/")
      ? "names a composite action of this repository as ./.github/actions/, which the lockfile does not follow; use $/.github/actions/<name>"
      : "is a local reference other than a job's ./.github/workflows/ call";
  }
  if (uses.startsWith("$/")) {
    const match = LOCAL_COMPOSITE.exec(uses);
    if (level !== "step" || !match)
      return "is a $/ reference other than a step's $/.github/actions/<name>";
    const directory = join(root, ".github/actions", match[1]);
    return files(directory, /^action\.ya?ml$/).length > 0
      ? null
      : `names ${uses}, which has no action.yml`;
  }
  if (DOCUMENTED_FULL_TAGS.has(uses)) return null;
  if (level === "job") {
    if (REMOTE_WORKFLOW_SHA.test(uses)) return null;
    if (uses.includes("/.github/workflows/"))
      return "calls a reusable workflow of another repository, which the lockfile does not pin, by something other than a full commit SHA";
  }
  if (MAJOR_TAG.test(uses)) return null;
  return /@[0-9a-f]{40}$/.test(uses)
    ? "names an action by a commit SHA; name its major tag and let the lockfile record the commit"
    : "names an action by something other than a major tag (@v<digits>) or a documented full tag";
}

// the problems of every reference under `root`, one message each.
export function checkActionReferences(root) {
  const problems = [];
  for (const reference of collectReferences(root)) {
    const problem = referenceProblem(root, reference);
    if (problem)
      problems.push(
        `${reference.file}: ${reference.where}: \`uses: ${reference.uses}\` ${problem}`,
      );
  }
  return problems;
}
