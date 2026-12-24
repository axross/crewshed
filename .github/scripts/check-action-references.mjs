// fails unless every `uses:` line of the workflows and composite actions follows
// the rule in action-references.mjs.
//
//   node .github/scripts/check-action-references.mjs [root]
//
// `root` is the directory holding `.github/`; it defaults to the repository the
// script sits in, and the test points it at scratch copies.
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { checkActionReferences } from "./action-references.mjs";

const root = resolve(
  process.argv[2] ?? join(dirname(fileURLToPath(import.meta.url)), "..", ".."),
);
const problems = checkActionReferences(root);
if (problems.length > 0) {
  for (const message of problems) console.error(`FAIL: ${message}`);
  console.error(`${problems.length} action reference(s) break the rule.`);
  process.exit(1);
}
console.log("Every action reference follows the rule.");
