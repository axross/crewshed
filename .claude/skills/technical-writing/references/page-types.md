# Page Types

## Choose the subject

A parsing library can keep the accepted input and its error behavior under
parsing even when three modules implement it. Within a product, a capability
can own its history, sharing and platform-specific presentation. Move a common
interaction or terminology decision into shared design when independent
capabilities use it. A design system covers reusable foundations and components.

**Guidelines:**

- SHOULD start with the decision a reader brings and where they look for it. Choose the owning subject, then choose the page type by the claim it establishes.
- SHOULD distinguish caller guarantees, shared design, implementation, contributing, operations and authority where the readers and decisions differ. Use the project's names, package boundaries and depth.
- SHOULD record a [placement convention](./operations.md#contributor-routes) when contributors face a meaningful choice between subjects.

## Engineering defaults

These recommended types describe the decision the reader needs to make.

| Type              | Reader's decision                                                    | What belongs together                                                                                                                     |
| ----------------- | -------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| Definition        | Does this case count, and what does the value mean?                  | A metric's population, eligibility, units, formula and weighting.                                                                         |
| Specification     | Which observable outcome may a consumer rely on?                     | Inputs, results, timing, failure behavior and guarantees for each mode.                                                                   |
| Convention        | Which practice does the team use where several satisfy the contract? | The selected practice, its reason and the alternative it rules out. Lint enforcement leaves this a convention.                            |
| Architecture      | Who owns this responsibility, and how does work cross the boundary?  | Components, control or data flow and dependencies. Identify implemented boundaries, adopted targets and illustrative examples explicitly. |
| Procedure         | Who runs this task and how do they know it succeeded?                | Entry conditions, prerequisites, ordered actions, checks and recovery.                                                                    |
| Policy (optional) | Who may authorize this action or grant an exception?                 | Shared restrictions, exception authority and reopening conditions, when governed independently of any one procedure.                      |

A table of configuration names, consumers and missing-value behavior can be a
single Specification when the reader needs those facts together.

**Guidelines:**

- SHOULD give each living page one primary type, a meaningful title and a short discovery description.
- SHOULD adopt the engineering vocabulary for a new bundle and preserve established project types and topic directories where readers or tools depend on them.

### Review the declared type

For each path in the validator's type list, write down the reader's question,
the claim this page owns and why the declared type helps the reader find that
claim. If answering requires several independent claims, identify the passages
and their owners. A project-specific name fits when readers use it for one
recognizable purpose and the page is maintained for that purpose.

Try the [type-review example](../assets/type-review-example/index.md). Both
pages have valid type strings. An editor reading their content should reach
these decisions:

| Page                                                          | Reader's question and the claim the page owns                                                                                                        | Editorial decision                                                                                                                                                                                                                   |
| ------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| [Notes](../assets/type-review-example/delivery-notes.md)      | How is the rate calculated? What does the API return for a zero denominator? What does the team do on Monday? Each answer can change independently.  | Flag the mixed `Description`. Put the formula in a Definition, the decimal or null return contract in a Specification, and the Monday reporting practice in a Convention. Link the pages where readers need to move between answers. |
| [Service registry](../assets/type-review-example/services.md) | Which team owns each production service today? The table owns the current service-to-team mapping and is updated as membership or ownership changes. | Accept `ServiceRegistry`. Readers can find the inventory by its established project type, and each entry answers the same question.                                                                                                  |
