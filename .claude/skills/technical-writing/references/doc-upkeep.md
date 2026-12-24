# Maintenance and Currency

Apply these rules in two modes. **Author:** plan how the document will be kept current. **Review:** read for the ownership and currency signals whose absence means the document will rot; raise each as a finding.

Stale documentation is worse than missing documentation: a doc that confidently asserts last year's behavior misroutes readers who would otherwise read the code. ARID — _Accept Repetition In Documentation_ — applies: minor restatement for navigation is fine, but full duplication of a non-trivial passage is a maintenance trap, so link the second occurrence to the first.

**Guidelines:**

- MUST treat **stale documentation as worse than missing documentation** — a doc that confidently asserts last year's behavior misroutes readers who would otherwise read the code.
- SHOULD pair every published doc with an owner, a review cadence, or a "last verified" date; ownerless docs decay silently.
- SHOULD give a doc set **one source of truth** for each fact; when the same fact lives in two places, both will drift, and the reader will land on whichever copy ranks higher in search.
- SHOULD link the second occurrence to the first rather than fully duplicating a non-trivial passage (ARID); minor restatement for navigation is fine, but full duplication is a maintenance trap.
- SHOULD keep documentation near the code it describes (in the repo, ideally under version control) so changes to the code prompt changes to the docs in the same review.
- SHOULD delete a doc when its content is wrong and not worth fixing; an actively misleading doc is a liability, and removing it is a positive contribution.
