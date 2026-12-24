// fails unless every installed skill copy is identical to axross/skills at the
// commit skills-lock.json records; skill-copies.mjs holds the rule.
//
//   node .github/scripts/check-skill-copies.mjs [root]
//
// `root` is the repository to check; it defaults to the one the script sits in.
// the library's address is not an argument or a variable, so nothing in a
// checkout or an environment can point the merge checks at another one.
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { runCheck } from "./skill-copies.mjs";

const root = resolve(
  process.argv[2] ?? join(dirname(fileURLToPath(import.meta.url)), "..", ".."),
);
process.exitCode = runCheck(root, { env: process.env });
