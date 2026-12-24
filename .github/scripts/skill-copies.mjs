// compares each installed skill copy under .claude/skills/, as Git tracks it,
// with skills/<name>/ of the shared library at the commit skills-lock.json
// records. only tree entries (path, mode and object id) are compared, so no file
// content is downloaded and nothing from the library is checked out or run.
import { spawnSync } from "node:child_process";
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  renameSync,
  rmSync,
} from "node:fs";
import { join, resolve } from "node:path";

const LIBRARY_URL = "https://github.com/axross/skills";
const LIBRARY = "axross/skills";
const SKILLS = ".claude/skills";
// the kept clones live in Git's own directory, shared by every worktree, where
// nothing a pull request holds can be checked out.
const CACHE = "crewshed-skill-copies";
const SKILL_NAME = /^[a-z0-9]+(-[a-z0-9]+)*$/;
const FULL_COMMIT = /^[0-9a-f]{40}$/;
const SNAPSHOT = /^[0-9a-f]{40}\.git$/;
const REGULAR_MODES = ["100644", "100755"];
const CLONE_TIMEOUT_MS = 60_000;

// without the caller's GIT_ variables, any of which could point Git at another
// repository, index or configuration.
function cleanEnv() {
  return Object.fromEntries(
    Object.entries(process.env).filter(([name]) => !name.startsWith("GIT_")),
  );
}

function git(args, options) {
  const result = spawnSync("git", args, {
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
    env: cleanEnv(),
    ...options,
  });
  if (result.status !== 0)
    throw new Error(
      (result.stderr || result.error?.message || "git failed").trim(),
    );
  return result.stdout;
}

const records = (output) => output.split("\0").filter(Boolean);

// the library is public and is read as a stranger would read it: no user
// configuration (so no url rewrite), netrc, credential helper or prompt.
function libraryGit(url, args, options) {
  return git(
    ["-c", "credential.helper=", "-c", "core.hooksPath=/dev/null", ...args],
    {
      ...options,
      env: {
        ...cleanEnv(),
        HOME: "/dev/null",
        GIT_CONFIG_GLOBAL: "/dev/null",
        GIT_TERMINAL_PROMPT: "0",
        GIT_ASKPASS: "",
        GIT_NO_LAZY_FETCH: "1",
        GIT_ALLOW_PROTOCOL: new URL(url).protocol.slice(0, -1),
      },
    },
  );
}

function isOnMain(url, library, commit) {
  try {
    libraryGit(url, [
      `--git-dir=${library}`,
      "merge-base",
      "--is-ancestor",
      commit,
      "refs/heads/main",
    ]);
    return true;
  } catch {
    return false;
  }
}

// a snapshot is a bare, blobless clone of the library's main branch, named by
// the commit main was at and never written again. a kept one is used only when
// every recorded commit is on its main, so it needs no network and cannot vouch
// for a commit that main did not hold. a clone is staged and then renamed, so an
// interrupted or concurrent run leaves no half-written snapshot under that name.
function openLibrary(cache, url, commits) {
  mkdirSync(cache, { recursive: true });
  const kept = readdirSync(cache)
    .filter((name) => SNAPSHOT.test(name))
    .map((name) => join(cache, name))
    .find((library) =>
      commits.every((commit) => isOnMain(url, library, commit)),
    );
  if (kept) return { library: kept };

  const staging = mkdtempSync(join(cache, "partial-"));
  try {
    libraryGit(
      url,
      [
        "clone",
        "--quiet",
        "--bare",
        "--filter=blob:none",
        "--single-branch",
        "--branch=main",
        "--no-tags",
        "--",
        url,
        staging,
      ],
      { timeout: CLONE_TIMEOUT_MS },
    );
    const head = libraryGit(url, [
      `--git-dir=${staging}`,
      "rev-parse",
      "refs/heads/main",
    ]).trim();
    const snapshot = join(cache, `${head}.git`);
    // a kept clone that cannot read its own main is damaged; make way for this one.
    if (!isOnMain(url, snapshot, head))
      rmSync(snapshot, { recursive: true, force: true });
    try {
      renameSync(staging, snapshot);
      return { library: snapshot };
    } catch {
      // another run holds the name; use this clone and discard it afterwards.
      return { library: staging, discard: staging };
    }
  } catch (error) {
    rmSync(staging, { recursive: true, force: true });
    throw error;
  }
}

function entryProblems(name, entry) {
  if (!SKILL_NAME.test(name))
    return [`skills-lock.json: ${JSON.stringify(name)} is not a skill name`];
  const problems = [];
  const expect = (field, holds, rule) => {
    if (!holds)
      problems.push(
        `${name}: skills-lock.json "${field}" ${rule}, found ${JSON.stringify(entry?.[field])}`,
      );
  };
  const skillPath = `skills/${name}/SKILL.md`;
  const { source, sourceType, commit, ref } = entry ?? {};
  expect("source", source === LIBRARY, `must be "${LIBRARY}"`);
  expect("sourceType", sourceType === "github", 'must be "github"');
  expect("skillPath", entry?.skillPath === skillPath, `must be "${skillPath}"`);
  expect("commit", FULL_COMMIT.test(commit), "must be a full commit SHA");
  // `ref` is the revision that was asked for. a tag or another branch is refused,
  // because what it named at the install cannot be settled from the lockfile.
  expect(
    "ref",
    ref === undefined ||
      ref === "main" ||
      (/^[0-9a-f]{7,40}$/i.test(ref) &&
        String(commit).startsWith(String(ref).toLowerCase())),
    'must be "main" or name "commit"',
  );
  return problems;
}

// reads `<mode> <type> <object> ...\t<path>` records into path -> mode and object.
function entries(output, objectField) {
  return new Map(
    records(output).map((record) => {
      const tab = record.indexOf("\t");
      const fields = record.slice(0, tab).split(" ");
      return [
        record.slice(tab + 1),
        { mode: fields[0], object: fields[objectField] },
      ];
    }),
  );
}

const skillOf = (path) => path.slice(SKILLS.length + 1).split("/")[0];

// how a file system that ignores case, Unicode compatibility forms, ignorable
// characters or (on Windows) trailing dots and spaces may read a path.
const folded = (path) =>
  path
    .normalize("NFKC")
    .replace(/\p{Default_Ignorable_Code_Point}/gu, "")
    .replaceAll("\\", "/")
    .replace(/[. ]+(?=\/|$)/g, "")
    .toLowerCase();

// everything that can be settled from the checkout alone.
function checkoutProblems(root, lock, index) {
  const problems = [];
  const status = git([
    "--no-optional-locks",
    "-C",
    root,
    "status",
    "--porcelain",
    "-z",
    "--no-renames",
    "--untracked-files=all",
    "--",
    SKILLS,
    "skills-lock.json",
  ]);
  for (const record of records(status)) {
    const path = record.slice(3);
    const owner = path.startsWith(`${SKILLS}/`) ? `${skillOf(path)}: ` : "";
    problems.push(`${owner}${path} has uncommitted changes`);
  }
  const prefix = `${SKILLS}/`;
  for (const [path, { mode }] of index) {
    const at = `${folded(path)}/`.lastIndexOf(prefix);
    if (at < 0) continue;
    const name = skillOf(path);
    // a path that only resembles a copy's could land among the copies on some
    // file system, or be dropped with them by `gh pr diff --exclude`.
    if (at > 0 || !`${path}/`.startsWith(prefix))
      problems.push(
        `${path} is tracked: "${prefix}" may only start a path, spelled exactly so`,
      );
    else if (path !== `${prefix}${name}` && Object.hasOwn(lock, name)) {
      if (!REGULAR_MODES.includes(mode))
        problems.push(`${name}: ${path} is not a regular file (mode ${mode})`);
    } else
      problems.push(
        `${path} is tracked but belongs to no skill in skills-lock.json`,
      );
  }
  return problems;
}

function copyProblems(url, library, name, commit, index) {
  if (!isOnMain(url, library, commit))
    return [`${name}: commit ${commit} is not on the library's main branch`];
  let upstream;
  try {
    upstream = entries(
      libraryGit(url, [
        `--git-dir=${library}`,
        "ls-tree",
        "-r",
        "-z",
        `${commit}:skills/${name}`,
      ]),
      2,
    );
  } catch {
    upstream = new Map();
  }
  if (upstream.size === 0)
    return [`${name}: the library has no files in skills/${name} at ${commit}`];

  const prefix = `${SKILLS}/${name}/`;
  const copy = new Map(
    [...index]
      .filter(([path]) => path.startsWith(prefix))
      .map(([path, entry]) => [path.slice(prefix.length), entry]),
  );
  const problems = [];
  for (const file of new Set([...upstream.keys(), ...copy.keys()])) {
    const theirs = upstream.get(file);
    const ours = copy.get(file);
    const report = (what) => problems.push(`${name}: ${prefix}${file} ${what}`);
    if (!ours) report("is missing from the copy");
    else if (!theirs) report("is not in the library");
    else if (!REGULAR_MODES.includes(theirs.mode))
      report(`is not a regular file in the library (mode ${theirs.mode})`);
    else if (ours.mode !== theirs.mode)
      report(`has mode ${ours.mode}, the library has ${theirs.mode}`);
    else if (ours.object !== theirs.object) report("differs from the library");
  }
  return problems;
}

// returns the problems found, and `unchecked`, the reason the copies could not
// be compared with the library, when it could not be read.
function checkSkillCopies(root, libraryUrl) {
  const lock = JSON.parse(
    readFileSync(join(root, "skills-lock.json"), "utf8"),
  ).skills;
  const index = entries(git(["-C", root, "ls-files", "--stage", "-z"]), 1);
  const problems = checkoutProblems(root, lock, index);

  const comparable = [];
  for (const [name, entry] of Object.entries(lock)) {
    const invalid = entryProblems(name, entry);
    problems.push(...invalid);
    if (invalid.length === 0) comparable.push([name, entry.commit]);
  }
  const result = { problems, skills: Object.keys(lock).length };
  if (comparable.length === 0) return result;

  const gitDirectory = resolve(
    root,
    git(["-C", root, "rev-parse", "--git-common-dir"]).trim(),
  );
  let opened;
  try {
    opened = openLibrary(join(gitDirectory, CACHE), libraryUrl, [
      ...new Set(comparable.map(([, commit]) => commit)),
    ]);
  } catch (error) {
    return { ...result, unchecked: error.message };
  }
  try {
    for (const [name, commit] of comparable)
      problems.push(
        ...copyProblems(libraryUrl, opened.library, name, commit, index),
      );
  } finally {
    if (opened.discard)
      rmSync(opened.discard, { recursive: true, force: true });
  }
  return result;
}

// prints the result and returns the exit status. GITHUB_ACTIONS=true means the
// merge checks, where copies that were not compared must not pass; elsewhere a
// library that cannot be read is reported and does not stop the person.
export function runCheck(
  root,
  { env, libraryUrl = LIBRARY_URL, log = console },
) {
  const { problems, unchecked, skills } = checkSkillCopies(root, libraryUrl);
  for (const message of problems) log.error(`FAIL: ${message}`);
  if (unchecked)
    log.error(
      `NOT CHECKED: the installed skill copies were not compared with ${LIBRARY}, which could not be read: ${unchecked}`,
    );
  if (problems.length > 0) {
    log.error(`${problems.length} problem(s) with the installed skill copies.`);
    return 1;
  }
  if (unchecked) return env.GITHUB_ACTIONS === "true" ? 1 : 0;
  log.log(`${skills} installed skill copies are identical to ${LIBRARY}.`);
  return 0;
}
