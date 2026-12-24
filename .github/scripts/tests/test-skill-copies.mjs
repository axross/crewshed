import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import {
  chmodSync,
  cpSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  renameSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { runCheck } from "../skill-copies.mjs";

// the fixtures are local repositories, so nothing here needs the network. the
// developer's own Git configuration, which may sign commits, stays out of them.
for (const name of Object.keys(process.env))
  if (name.startsWith("GIT_")) delete process.env[name];
Object.assign(process.env, {
  GIT_CONFIG_GLOBAL: "/dev/null",
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_AUTHOR_NAME: "Test",
  GIT_AUTHOR_EMAIL: "test@example.invalid",
  GIT_COMMITTER_NAME: "Test",
  GIT_COMMITTER_EMAIL: "test@example.invalid",
});

const command = join(
  dirname(fileURLToPath(import.meta.url)),
  "..",
  "check-skill-copies.mjs",
);
const scratch = mkdtempSync(join(tmpdir(), "skill-copies-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
// Git's default ignore file and the check's own calls look here.
Object.assign(process.env, { HOME: scratch, XDG_CONFIG_HOME: scratch });

const git = (root, ...args) =>
  execFileSync("git", ["-C", root, ...args], { encoding: "utf8" }).trim();

function write(root, path, text) {
  mkdirSync(dirname(join(root, path)), { recursive: true });
  writeFileSync(join(root, path), text);
}

function commit(root) {
  git(root, "add", "--all");
  git(root, "commit", "--quiet", "--allow-empty", "--message", "change");
  return git(root, "rev-parse", "HEAD");
}

function makeExecutable(root, path) {
  chmodSync(join(root, path), 0o755);
  git(root, "update-index", "--add", "--chmod=+x", path);
}

// a tracked symbolic link, made through the index so that the test also runs
// where the file system cannot make one.
function makeLink(root, path) {
  write(root, "link-target", "SKILL.md");
  const object = git(root, "hash-object", "-w", "link-target");
  rmSync(join(root, "link-target"));
  rmSync(join(root, path), { force: true });
  git(root, "update-index", "--add", "--cacheinfo", `120000,${object},${path}`);
  git(root, "commit", "--quiet", "--message", "link");
  git(root, "checkout", "--", path);
}

let count = 0;
function repository(name) {
  count += 1;
  const root = join(scratch, `${count}-${name}`);
  mkdirSync(root, { recursive: true });
  git(root, "init", "--quiet", "--initial-branch=main");
  git(root, "config", "uploadpack.allowFilter", "true");
  return root;
}

// a library with two skills on main and one more commit on another branch, and a
// project that holds a committed copy of both skills at the head of main.
function fixture() {
  const library = repository("library");
  write(library, "skills/alpha/SKILL.md", "alpha\n");
  write(library, "skills/alpha/scripts/run.mjs", "run\n");
  write(library, "skills/beta/SKILL.md", "beta\n");
  git(library, "add", "--all");
  makeExecutable(library, "skills/alpha/scripts/run.mjs");
  const main = commit(library);
  git(library, "switch", "--quiet", "--create", "other");
  write(library, "skills/alpha/SKILL.md", "not on main\n");
  const other = commit(library);
  git(library, "switch", "--quiet", "main");

  const project = repository("project");
  cpSync(join(library, "skills"), join(project, ".claude/skills"), {
    recursive: true,
  });
  const lock = Object.fromEntries(
    ["alpha", "beta"].map((name) => [
      name,
      {
        source: "axross/skills",
        ref: main,
        commit: main,
        sourceType: "github",
        skillPath: `skills/${name}/SKILL.md`,
      },
    ]),
  );
  const saveLock = () =>
    write(project, "skills-lock.json", JSON.stringify({ skills: lock }));
  saveLock();
  git(project, "add", "--all");
  makeExecutable(project, ".claude/skills/alpha/scripts/run.mjs");
  git(project, "commit", "--quiet", "--message", "copies");
  return { library, project, lock, saveLock, main, other };
}

function check({ library, project }, { mergeChecks = false } = {}) {
  const lines = [];
  const collect = (line) => lines.push(line);
  const status = runCheck(project, {
    env: mergeChecks ? { GITHUB_ACTIONS: "true" } : {},
    libraryUrl: pathToFileURL(library).href,
    log: { log: collect, error: collect },
  });
  return { status, output: lines.join("\n") };
}

function assertPasses(repositories) {
  const { status, output } = check(repositories);
  assert.equal(status, 0, output);
  assert.match(output, /identical to axross\/skills/);
}

function assertFails(repositories, message) {
  const { status, output } = check(repositories);
  assert.equal(status, 1, output);
  assert.match(output, message);
}

const COPY = ".claude/skills/alpha/SKILL.md";
const SCRIPT = ".claude/skills/alpha/scripts/run.mjs";

test("identical copies pass, with or without a requested ref", () => {
  const repositories = fixture();
  assertPasses(repositories);
  delete repositories.lock.alpha.ref;
  repositories.lock.beta.ref = "main";
  repositories.saveLock();
  commit(repositories.project);
  assertPasses(repositories);
  repositories.lock.beta.ref = repositories.main.slice(0, 7).toUpperCase();
  repositories.saveLock();
  commit(repositories.project);
  assertPasses(repositories);
});

// each change is committed, so only the comparison can find it.
const COMMITTED = [
  [
    "a changed file",
    (project) => write(project, COPY, "changed\n"),
    /alpha: \.claude\/skills\/alpha\/SKILL\.md differs from the library/,
  ],
  [
    "an added file",
    (project) => write(project, ".claude/skills/alpha/extra.md", "extra\n"),
    /alpha: \.claude\/skills\/alpha\/extra\.md is not in the library/,
  ],
  [
    "a missing file",
    (project) => rmSync(join(project, SCRIPT)),
    /alpha: \.claude\/skills\/alpha\/scripts\/run\.mjs is missing from the copy/,
  ],
  [
    "a file directly under the skills directory",
    (project) => write(project, ".claude/skills/stray.md", "stray\n"),
    /\.claude\/skills\/stray\.md is tracked but belongs to no skill/,
  ],
  [
    "a file in a directory the lockfile does not list",
    (project) => write(project, ".claude/skills/gamma/SKILL.md", "gamma\n"),
    /\.claude\/skills\/gamma\/SKILL\.md is tracked but belongs to no skill/,
  ],
];

for (const [title, change, message] of COMMITTED)
  test(`${title} fails`, () => {
    const repositories = fixture();
    change(repositories.project);
    commit(repositories.project);
    assertFails(repositories, message);
  });

const RESEMBLING = [
  ".claude/Skills/alpha/extra.md",
  ".Claude/skills/alpha/extra.md",
  ".claude/\u017fkills/alpha/extra.md",
  ".cla\u200cude/skills/alpha/extra.md",
  ".claude./skills/alpha/extra.md",
  ".claude\\skills\\alpha\\extra.md",
  ".CLAUDE/SKILLS",
  "tools/x b/.claude/skills/alpha/run.sh",
  ".claude/skills/alpha/x b/.claude/skills/beta/run.sh",
];

test("a path that only resembles a copy's fails", () => {
  const repositories = fixture();
  const { project } = repositories;
  const object = git(project, "rev-parse", `HEAD:${COPY}`);
  git(project, "config", "core.protectHFS", "false");
  git(project, "config", "core.protectNTFS", "false");
  for (const path of RESEMBLING)
    git(
      project,
      "update-index",
      "--add",
      "--cacheinfo",
      "100644",
      object,
      path,
    );
  git(project, "commit", "--quiet", "--message", "resembling");
  const { status, output } = check(repositories);
  assert.equal(status, 1, output);
  for (const path of RESEMBLING)
    assert.ok(output.includes(`FAIL: ${path} is tracked: `), path);
});

test("a changed file mode fails", () => {
  const repositories = fixture();
  const { project } = repositories;
  chmodSync(join(project, SCRIPT), 0o644);
  git(project, "update-index", "--chmod=-x", SCRIPT);
  git(project, "commit", "--quiet", "--message", "mode");
  assertFails(
    repositories,
    /alpha: .*run\.mjs has mode 100644, the library has 100755/,
  );
});

test("a symbolic link in a copy fails", () => {
  const repositories = fixture();
  makeLink(repositories.project, COPY);
  assertFails(
    repositories,
    /alpha: .*SKILL\.md is not a regular file \(mode 120000\)/,
  );
});

test("a symbolic link in the library fails", () => {
  const repositories = fixture();
  const { library, lock, saveLock, project } = repositories;
  makeLink(library, "skills/alpha/SKILL.md");
  lock.alpha.commit = lock.alpha.ref = git(library, "rev-parse", "HEAD");
  saveLock();
  commit(project);
  assertFails(
    repositories,
    /alpha: .*SKILL\.md is not a regular file in the library/,
  );
});

const UNCOMMITTED = [
  ["an unstaged change", (project) => write(project, COPY, "edited\n"), COPY],
  [
    "a staged change",
    (project) => {
      write(project, COPY, "edited\n");
      git(project, "add", COPY);
    },
    COPY,
  ],
  [
    "an untracked file",
    (project) => write(project, ".claude/skills/alpha/new.md", "new\n"),
    ".claude/skills/alpha/new.md",
  ],
];

for (const [title, change, path] of UNCOMMITTED)
  test(`${title} in a copy fails`, () => {
    const repositories = fixture();
    change(repositories.project);
    assertFails(
      repositories,
      new RegExp(`alpha: ${path} has uncommitted changes`),
    );
  });

test("an uncommitted change to skills-lock.json fails", () => {
  const repositories = fixture();
  repositories.lock.alpha.ref = "main";
  repositories.saveLock();
  assertFails(repositories, /FAIL: skills-lock\.json has uncommitted changes/);
});

const ENTRIES = [
  ["no commit", { commit: undefined }, /alpha: .*"commit" must be a full/],
  ["a short commit", { commit: "abc1234" }, /alpha: .*"commit" must be a full/],
  [
    "another source",
    { source: "example/skills" },
    /alpha: .*"source" must be "axross\/skills"/,
  ],
  [
    "another source type",
    { sourceType: "git" },
    /alpha: .*"sourceType" must be "github"/,
  ],
  [
    "another skill's directory",
    { skillPath: "skills/beta/SKILL.md" },
    /alpha: .*"skillPath" must be "skills\/alpha\/SKILL\.md"/,
  ],
  ...[
    ["a requested commit other than the recorded one", "a".repeat(40)],
    ["a requested short commit other than the recorded one", "a".repeat(7)],
    ["a requested tag", "v2.0.0"],
    ["a requested branch other than main", "other"],
  ].map(([title, ref]) => [
    title,
    { ref },
    /alpha: .*"ref" must be "main" or name "commit"/,
  ]),
];

// what the comparison prints, which a refused entry must not get as far as.
const REACHED_GIT =
  /not on the library's main|library has no files|missing from the copy/;

for (const [title, fields, message] of ENTRIES)
  test(`a lock entry with ${title} fails`, () => {
    const repositories = fixture();
    Object.assign(repositories.lock.alpha, fields);
    repositories.saveLock();
    commit(repositories.project);
    assertFails(repositories, message);
    assert.doesNotMatch(check(repositories).output, REACHED_GIT);
  });

test("an unsafe skill name fails and reaches neither a path nor Git", () => {
  const repositories = fixture();
  const { lock, saveLock, project } = repositories;
  lock["../alpha"] = lock.alpha;
  lock["--upload-pack=x"] = lock.alpha;
  saveLock();
  commit(project);
  const { status, output } = check(repositories);
  assert.equal(status, 1, output);
  assert.match(output, /"\.\.\/alpha" is not a skill name/);
  assert.match(output, /"--upload-pack=x" is not a skill name/);
  assert.doesNotMatch(output, REACHED_GIT);
});

test("a commit that is not on the library's main branch fails", () => {
  const repositories = fixture();
  const { lock, saveLock, project, other } = repositories;
  lock.alpha.commit = lock.alpha.ref = other;
  saveLock();
  write(project, COPY, "not on main\n");
  commit(project);
  assertFails(
    repositories,
    new RegExp(`alpha: commit ${other} is not on the library's main branch`),
  );
});

test("a skill the library does not hold at that commit fails", () => {
  const repositories = fixture();
  const { lock, saveLock, project } = repositories;
  lock.gamma = { ...lock.alpha, skillPath: "skills/gamma/SKILL.md" };
  saveLock();
  commit(project);
  assertFails(repositories, /gamma: the library has no files in skills\/gamma/);
});

test("a second run needs no library, and still fails a changed copy", () => {
  const repositories = fixture();
  assertPasses(repositories);
  renameSync(repositories.library, `${repositories.library}-gone`);
  assertPasses(repositories);
  write(repositories.project, COPY, "changed\n");
  commit(repositories.project);
  assertFails(repositories, /SKILL\.md differs from the library/);
});

test("a commit newer than the kept clone is fetched again", () => {
  const repositories = fixture();
  const { library, project, lock, saveLock } = repositories;
  assertPasses(repositories);
  write(library, "skills/beta/SKILL.md", "newer\n");
  lock.beta.commit = lock.beta.ref = commit(library);
  saveLock();
  write(project, ".claude/skills/beta/SKILL.md", "newer\n");
  commit(project);
  assertPasses(repositories);
  const kept = readdirSync(join(project, ".git/crewshed-skill-copies"));
  assert.equal(kept.length, 2, kept.join());
});

test("a damaged kept clone is replaced", () => {
  const repositories = fixture();
  assertPasses(repositories);
  const cache = join(repositories.project, ".git/crewshed-skill-copies");
  const [kept] = readdirSync(cache);
  rmSync(join(cache, kept, "objects"), { recursive: true });
  mkdirSync(join(cache, kept, "objects"));
  assertPasses(repositories);
  assert.deepEqual(readdirSync(cache), [kept]);
  renameSync(repositories.library, `${repositories.library}-gone`);
  assertPasses(repositories);
});

test("a linked worktree is checked and shares the kept clone", () => {
  const repositories = fixture();
  const { project, library } = repositories;
  const linked = `${project}-linked`;
  git(project, "worktree", "add", "--quiet", "--detach", linked);
  assertPasses({ library, project: linked });
  renameSync(library, `${library}-gone`);
  assertPasses(repositories);
});

// runs `body` with the given variables set, as a hostile environment would.
function withEnvironment(variables, body) {
  const saved = { ...process.env };
  Object.assign(process.env, variables);
  try {
    body();
  } finally {
    for (const name of Object.keys(variables))
      if (name in saved) process.env[name] = saved[name];
      else delete process.env[name];
  }
}

// each way of passing Git a url rewrite, which would send the clone elsewhere.
const REWRITES = [
  ["a global configuration file", (file) => ({ GIT_CONFIG_GLOBAL: file })],
  [
    "the XDG configuration directory",
    (file) => ({ XDG_CONFIG_HOME: dirname(dirname(file)) }),
  ],
  [
    "variables",
    (file, key, value) => ({
      GIT_CONFIG_COUNT: "1",
      GIT_CONFIG_KEY_0: key,
      GIT_CONFIG_VALUE_0: value,
    }),
  ],
];

for (const [title, variables] of REWRITES)
  test(`a url rewrite in ${title} does not redirect the library`, () => {
    const repositories = fixture();
    const url = pathToFileURL(repositories.library).href;
    const file = join(`${repositories.project}-xdg`, "git", "config");
    write(
      dirname(file),
      "config",
      `[url "file:///nowhere"]\n\tinsteadOf = ${url}\n`,
    );
    withEnvironment(variables(file, "url.file:///nowhere.insteadOf", url), () =>
      assertPasses(repositories),
    );
  });

test("a GIT_DIR in the environment does not swap the repository", () => {
  const clean = fixture();
  const repositories = fixture();
  write(repositories.project, COPY, "changed\n");
  commit(repositories.project);
  withEnvironment({ GIT_DIR: join(clean.project, ".git") }, () =>
    assertFails(repositories, /SKILL\.md differs from the library/),
  );
});

test("an unreadable library fails only in the merge checks", () => {
  const repositories = fixture();
  renameSync(repositories.library, `${repositories.library}-gone`);
  for (const mergeChecks of [true, false]) {
    const { status, output } = check(repositories, { mergeChecks });
    assert.equal(status, mergeChecks ? 1 : 0, output);
    assert.match(output, /NOT CHECKED/);
    assert.doesNotMatch(output, /identical/);
  }
  // an interrupted clone leaves nothing behind.
  assert.deepEqual(
    readdirSync(join(repositories.project, ".git/crewshed-skill-copies")),
    [],
  );
});

test("what the checkout alone shows still fails without the library", () => {
  const repositories = fixture();
  renameSync(repositories.library, `${repositories.library}-gone`);
  makeLink(repositories.project, COPY);
  assertFails(repositories, /not a regular file \(mode 120000\)/);
});

test("the command checks the repository it is given and exits non-zero", () => {
  const { project, lock, saveLock } = fixture();
  // no entry is comparable, so the command never reads the real library.
  delete lock.alpha.commit;
  delete lock.beta.commit;
  saveLock();
  commit(project);
  const result = spawnSync(process.execPath, [command, project], {
    encoding: "utf8",
  });
  assert.equal(result.status, 1, result.stderr);
  assert.match(result.stderr, /beta: skills-lock\.json "commit"/);
});
