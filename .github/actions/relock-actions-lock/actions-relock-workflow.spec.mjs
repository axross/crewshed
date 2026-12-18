import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { describe, it } from "node:test";
import { asList, readWorkflow } from "../../scripts/workflow-reader.mjs";
import {
  ROOT,
  SECRETS_CONTEXT,
  inputProblems,
  mentions,
  swallowedFailures,
} from "./relock-spec-support.mjs";

// guards the trust split of Actions Relock, which docs/security/actions-lockfile.md
// states: only `relock` runs the third-party `github/gh-actions-lock`, with no
// write scope; `propose` and `report` run only actions of the `actions/`
// organization and this repository's composite actions; no checkout keeps a
// credential; only `propose` reads the optional secret; and the two composite
// actions that name `github/gh-actions-lock` name one version. it also checks that
// every link the relock scripts write resolves to a heading of this repository's
// documents. a pull request can edit this spec, so it flags an accidental change
// only.
const WORKFLOW = ".github/workflows/actions-relock.yaml";
const SECRET = "ACTIONS_RELOCK_GITHUB_TOKEN";
// the runner reads context and property names without regard to case.
const SECRET_NAME = new RegExp(SECRET, "i");
const SECRET_READ = new RegExp(`\\bsecrets\\s*\\.\\s*${SECRET}\\b`, "i");
const THIRD_PARTY_PREFIX = "github/gh-actions-lock@";
const LOCAL_ACTION = /^\$\/\.github\/actions\/([a-z0-9-]+)$/;
const EXPECTED_PERMISSIONS = {
  relock: { contents: "read" },
  propose: { contents: "read" },
  report: { contents: "read", issues: "write" },
};

function readComposites(root) {
  const directory = join(root, ".github/actions");
  return Object.fromEntries(
    readdirSync(directory, { withFileTypes: true })
      .filter(
        (entry) =>
          entry.isDirectory() &&
          existsSync(join(directory, entry.name, "action.yml")),
      )
      .map((entry) => [
        entry.name,
        readWorkflow(join(directory, entry.name, "action.yml")),
      ]),
  );
}

// the steps of a job, and of each composite action they name, nested ones included.
function stepsOfJob(job, composites, problems, where) {
  const steps = [];
  const visit = (list, owner) => {
    for (const candidate of list ?? []) {
      steps.push(candidate);
      if (typeof candidate.uses !== "string") continue;
      const local = LOCAL_ACTION.exec(candidate.uses);
      if (!local) continue;
      if (composites[local[1]])
        visit(composites[local[1]].runs?.steps, local[1]);
      else
        problems.push(
          `${where}: ${owner} names ${candidate.uses}, which is not a composite action`,
        );
    }
  };
  visit(job.steps, "the job");
  return steps;
}

// every way the workflow departs from the trust split, one message each.
export function trustSplitProblems({ workflow, composites }) {
  const problems = [];
  const same = (actual, expected) =>
    JSON.stringify(actual) === JSON.stringify(expected);
  if (!same({ ...workflow.permissions }, { contents: "read" }))
    problems.push(
      "the workflow's top-level permissions are not contents: read",
    );
  if (!same(Object.keys(workflow.jobs), Object.keys(EXPECTED_PERMISSIONS)))
    problems.push(
      `the jobs are ${Object.keys(workflow.jobs)}, not relock, propose and report`,
    );
  // any use of the secrets context counts, however it is spelled: secrets.NAME,
  // secrets['NAME'], toJSON(secrets) or a job's `secrets: inherit`.
  const secretMentions = mentions(
    JSON.stringify([workflow, composites]),
    SECRETS_CONTEXT,
  );
  if (
    secretMentions !== 1 ||
    !SECRET_READ.test(JSON.stringify(workflow.jobs.propose ?? {}))
  )
    problems.push(
      `the workflow and the composite actions mention secrets ${secretMentions} times, not once as secrets.${SECRET} in propose`,
    );

  for (const [name, job] of Object.entries(workflow.jobs)) {
    const where = `job ${name}`;
    const expected = EXPECTED_PERMISSIONS[name];
    if (
      expected &&
      !same(
        Object.entries({ ...job.permissions }).sort(),
        Object.entries(expected).sort(),
      )
    )
      problems.push(
        `${where}: permissions are ${JSON.stringify({ ...job.permissions })}, not ${JSON.stringify(expected)}`,
      );
    if (job["runs-on"] !== "ubuntu-latest")
      problems.push(`${where}: does not run on ubuntu-latest`);
    if (job.environment !== undefined)
      problems.push(`${where}: names an environment`);
    const [first] = job.steps ?? [];
    if (!/^actions\/checkout@v\d+$/.test(first?.uses ?? ""))
      problems.push(`${where}: does not start with actions/checkout`);
    const reads = SECRET_NAME.test(JSON.stringify(job));
    if (reads !== (name === "propose"))
      problems.push(`${where}: ${reads ? "reads" : "does not read"} ${SECRET}`);

    const steps = stepsOfJob(job, composites, problems, where);
    if (job["continue-on-error"] !== undefined)
      problems.push(`${where}: continue-on-error lets the job fail unseen`);
    for (const candidate of steps)
      if (candidate["continue-on-error"] !== undefined)
        problems.push(`${where}: a step has continue-on-error`);
    for (const candidate of steps)
      if (
        /^actions\/checkout@/.test(candidate.uses ?? "") &&
        candidate.with?.["persist-credentials"] !== "false"
      )
        problems.push(`${where}: a checkout keeps its credential`);
    const used = steps.flatMap((candidate) =>
      typeof candidate.uses === "string" ? [candidate.uses] : [],
    );
    const thirdParty = used.filter(
      (uses) => !uses.startsWith("actions/") && !LOCAL_ACTION.test(uses),
    );
    const allowed = name === "relock" ? 1 : 0;
    if (
      thirdParty.length !== allowed ||
      thirdParty.some((uses) => !uses.startsWith(THIRD_PARTY_PREFIX))
    )
      problems.push(
        `${where}: runs ${thirdParty.join(", ") || "no third-party action"} outside the trust split`,
      );
  }

  const versions = new Set(
    Object.values(composites).flatMap((action) =>
      (action.runs?.steps ?? [])
        .map((candidate) => candidate.uses)
        .filter((uses) => uses?.startsWith(THIRD_PARTY_PREFIX)),
    ),
  );
  if (versions.size !== 1)
    problems.push(
      `the composite actions name ${versions.size} versions of github/gh-actions-lock: ${[...versions]}`,
    );
  return problems;
}

// the heading anchors that GitHub makes for the Markdown source: lower case, no
// punctuation but `-` and `_`, spaces as `-`, outside code fences.
export function headingAnchors(markdown) {
  const anchors = new Set();
  let fenced = false;
  for (const line of markdown.split("\n")) {
    if (/^\s*```/.test(line)) fenced = !fenced;
    const heading = !fenced && /^#{1,6}\s+(.*?)\s*#*$/.exec(line);
    if (heading)
      anchors.add(
        heading[1]
          .toLowerCase()
          .replace(/`/g, "")
          .replace(/[^a-z0-9 _-]/g, "")
          .replaceAll(" ", "-"),
      );
  }
  return anchors;
}

// the document and anchor constants of a script, as `<name>_document` / `<name>_anchor` pairs,
// and the problem of each pair whose document or heading `read` does not find.
export function linkProblems(script, read) {
  const constants = Object.fromEntries(
    [...script.matchAll(/^([a-z_]+)=(\S+)$/gm)].map((match) => [
      match[1],
      match[2],
    ]),
  );
  const documents = Object.keys(constants).filter((key) =>
    key.endsWith("_document"),
  );
  const problems =
    documents.length === 0 ? ["the script names no document"] : [];
  for (const key of documents) {
    const anchor = constants[key.replace(/_document$/, "_anchor")];
    const markdown = read(constants[key]);
    if (markdown === null) problems.push(`${constants[key]} does not exist`);
    else if (anchor === undefined)
      problems.push(`${key} has no anchor constant`);
    else if (!headingAnchors(markdown).has(anchor))
      problems.push(`${constants[key]} has no heading for #${anchor}`);
  }
  return problems;
}

const readRepositoryFile = (path) =>
  existsSync(join(ROOT, path)) ? readFileSync(join(ROOT, path), "utf8") : null;

describe("Actions Relock", () => {
  const workflow = readWorkflow(join(ROOT, WORKFLOW));
  const composites = readComposites(ROOT);
  const current = { workflow, composites };
  // a copy that a test may change without touching the files.
  const copy = () => ({
    ...current,
    workflow: structuredClone(workflow),
    composites: structuredClone(composites),
  });

  it("runs weekly on Fridays at 17:23 UTC and on demand, one run at a time", () => {
    assert.deepEqual(Object.keys(workflow.on), [
      "schedule",
      "workflow_dispatch",
    ]);
    assert.deepEqual(
      workflow.on.schedule.map((entry) => ({ ...entry })),
      [{ cron: "23 17 * * 5" }],
    );
    assert.equal(workflow.concurrency.group, "${{ github.workflow }}");
    assert.equal(workflow.concurrency["cancel-in-progress"], "false");
  });

  it("proposes only when the lockfile changed and reports only after a relock that succeeded", () => {
    // a failed relock skips report, so it writes no issue and GitHub's failed-run notice is the signal.
    assert.equal(workflow.jobs.propose.needs, "relock");
    assert.equal(
      workflow.jobs.propose.if,
      "needs.relock.outputs.changed == 'true'",
    );
    assert.deepEqual(asList(workflow.jobs.report.needs), ["relock", "propose"]);
    assert.equal(
      workflow.jobs.report.if,
      "${{ !cancelled() && needs.relock.result == 'success' }}",
    );
  });

  it("lets no step of any composite action swallow a failure", () => {
    for (const [name, action] of Object.entries(composites))
      assert.deepEqual(swallowedFailures(action), [], name);
  });

  it("keeps the trust split", () => {
    assert.deepEqual(trustSplitProblems(current), []);
  });

  it("calls exactly the three relock composite actions", () => {
    const named = Object.values(workflow.jobs).flatMap((job) =>
      (job.steps ?? []).flatMap((candidate) => {
        const local = LOCAL_ACTION.exec(candidate.uses ?? "");
        return local ? [local[1]] : [];
      }),
    );
    assert.deepEqual(named.sort(), [
      "propose-actions-relock",
      "relock-actions-lock",
      "report-actions-relock",
    ]);
  });

  it("refuses a missing or undeclared input, which actionlint no longer checks", () => {
    const caller = { file: "w.yaml", where: "job j, step 1", with: {} };
    assert.deepEqual(
      inputProblems([{ ...caller, with: { args: "--verify" } }]),
      ["w.yaml: job j, step 1: passes undeclared input args"],
    );
    assert.deepEqual(
      inputProblems([caller], { changed: { required: "true" } }),
      ["w.yaml: job j, step 1: omits required input changed"],
    );
    assert.deepEqual(
      inputProblems([{ ...caller, with: { token: "x" } }], {
        token: { required: "false" },
      }),
      [],
    );
  });

  describe("fails the trust split on", () => {
    const refused = (change, pattern) => {
      const altered = copy();
      change(altered);
      const problems = trustSplitProblems(altered);
      assert.ok(
        problems.some((problem) => pattern.test(problem)),
        `${pattern} not in ${JSON.stringify(problems)}`,
      );
    };

    it("an added permission", () => {
      refused(
        ({ workflow: w }) => (w.jobs.relock.permissions.issues = "write"),
        /job relock: permissions/,
      );
      refused(
        ({ workflow: w }) =>
          (w.jobs.propose.permissions["pull-requests"] = "write"),
        /job propose: permissions/,
      );
      refused(
        ({ workflow: w }) => (w.jobs.report.permissions.contents = "write"),
        /job report: permissions/,
      );
      refused(
        ({ workflow: w }) => (w.permissions.issues = "write"),
        /top-level permissions/,
      );
    });

    it("a second job that reads the token", () => {
      for (const job of ["relock", "report"])
        refused(
          ({ workflow: w }) => {
            w.jobs[job].steps[1].with = {
              "github-token": `\${{ secrets.${SECRET} }}`,
            };
          },
          new RegExp(`job ${job}: reads`),
        );
    });

    it("a read of the token in another job, in any case", () => {
      for (const job of ["relock", "report"])
        refused(
          ({ workflow: w }) => {
            w.jobs[job].steps[1].with = {
              "github-token": "${{ Secrets.actions_relock_github_token }}",
            };
          },
          new RegExp(`job ${job}: reads`),
        );
    });

    it("a token that propose no longer reads", () => {
      refused(
        ({ workflow: w }) => (w.jobs.propose.steps[1].with = {}),
        /job propose: does not read/,
      );
    });

    it("a secret other than the optional token, however it is spelled", () => {
      const spellings = [
        "${{ secrets.OTHER }}",
        "${{ secrets['OTHER'] }}",
        "${{ toJSON(secrets) }}",
        "${{ SECRETS.other }}",
        "${{ Secrets.actions_relock_github_token }}",
      ];
      for (const spelling of spellings)
        refused(({ workflow: w }) => {
          w.jobs.report.steps[1].with.assignee = spelling;
        }, /mention secrets 2 times/);
      refused(({ workflow: w }) => {
        w.jobs.report.secrets = "inherit";
      }, /mention secrets 2 times/);
      refused(({ composites: c }) => {
        c["report-actions-relock"].runs.steps[1].env.OTHER =
          "${{ secrets.OTHER }}";
      }, /mention secrets 2 times/);
    });

    it("a third-party action added to propose or report", () => {
      for (const job of ["propose", "report"])
        refused(
          ({ workflow: w }) =>
            w.jobs[job].steps.push({ name: "Extra", uses: "example/extra@v1" }),
          new RegExp(`job ${job}: runs example/extra@v1`),
        );
    });

    it("a third-party action added inside a composite action that propose or report call", () => {
      refused(
        ({ composites: c }) =>
          c["propose-actions-relock"].runs.steps.push({
            uses: "example/extra@v1",
          }),
        /job propose: runs example\/extra@v1/,
      );
      refused(
        ({ composites: c }) =>
          c["report-actions-relock"].runs.steps.push({
            uses: c["relock-actions-lock"].runs.steps[0].uses,
          }),
        /job report: runs github\/gh-actions-lock@/,
      );
    });

    it("a second third-party action in relock", () => {
      refused(
        ({ workflow: w }) =>
          w.jobs.relock.steps.push({ uses: "example/extra@v1" }),
        /job relock: runs/,
      );
    });

    it("a checkout that keeps its credential", () => {
      refused(
        ({ workflow: w }) =>
          (w.jobs.report.steps[0].with["persist-credentials"] = "true"),
        /job report: a checkout keeps its credential/,
      );
    });

    it("a checkout inside a composite action that keeps its credential", () => {
      refused(({ composites: c }) => {
        c["report-actions-relock"].runs.steps.unshift({
          uses: "actions/checkout@v7",
          with: { "persist-credentials": "true" },
        });
      }, /job report: a checkout keeps its credential/);
      refused(({ composites: c }) => {
        c["propose-actions-relock"].runs.steps.unshift({
          uses: "actions/checkout@v7",
        });
      }, /job propose: a checkout keeps its credential/);
    });

    it("a step or a job that lets a failure pass", () => {
      for (const job of ["propose", "report"])
        refused(
          ({ workflow: w }) => {
            w.jobs[job].steps[1]["continue-on-error"] = "true";
          },
          new RegExp(`job ${job}: a step has continue-on-error`),
        );
      refused(({ workflow: w }) => {
        w.jobs.propose["continue-on-error"] = "true";
      }, /job propose: continue-on-error lets the job fail/);
      refused(({ composites: c }) => {
        c["propose-actions-relock"].runs.steps[0]["continue-on-error"] = "true";
      }, /job propose: a step has continue-on-error/);
    });

    it("an environment", () => {
      refused(
        ({ workflow: w }) => (w.jobs.propose.environment = "release"),
        /job propose: names an environment/,
      );
    });

    it("a version of github/gh-actions-lock that differs between the composite actions", () => {
      refused(
        ({ composites: c }) =>
          (c["relock-actions-lock"].runs.steps[0].uses =
            "github/gh-actions-lock@verify/v0.0.0"),
        /2 versions of github\/gh-actions-lock/,
      );
    });
  });

  describe("the links that the scripts write", () => {
    for (const name of ["propose-actions-relock", "report-actions-relock"]) {
      it(`point to headings that exist, in ${name}`, () => {
        const script = readFileSync(
          join(ROOT, `.github/actions/${name}/${name}.sh`),
          "utf8",
        );
        assert.deepEqual(linkProblems(script, readRepositoryFile), []);
      });
    }

    it("are refused when the document or the heading is missing", () => {
      const script = "reading_document=docs/guide.md\nreading_anchor=reading\n";
      assert.deepEqual(
        linkProblems(script, () => "# Guide\n\n## Reading\n"),
        [],
      );
      assert.deepEqual(
        linkProblems(script, () => "# Guide\n\n## Other\n"),
        ["docs/guide.md has no heading for #reading"],
      );
      assert.deepEqual(
        linkProblems(script, () => null),
        ["docs/guide.md does not exist"],
      );
      assert.deepEqual(
        linkProblems("reading_document=docs/guide.md\n", () => "# Guide\n"),
        ["reading_document has no anchor constant"],
      );
      assert.deepEqual(
        linkProblems("title=x\n", () => ""),
        ["the script names no document"],
      );
    });
  });
});
