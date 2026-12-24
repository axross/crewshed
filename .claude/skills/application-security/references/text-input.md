# Text Input

## Converting Strings

Check query, route, form (even numeric selects) and environment text as
strings first. Handle absence (missing query `null`, unset env `undefined`)
before conversion. Never stringify possible absence. Before numeric or
big-integer conversion guard blanks, which become zero. Reject missing,
blank or `abc` for required amounts but allow a valid `0`.

Parse booleans including headers and toggles by vocabulary. Reject unknowns
like `maybe`. Truthiness misreads `false` and `0`. Prefer explicit custom
true and false sets. Treat missing checkboxes as absent and default explicitly.

## Form Submission

Use input shapes for fields and defaults, parsed output for submission.
Prefer pure checks when no conversion is needed so validation cannot
change the submitted value. Attach every cross-field error to the field to correct. A failed conversion
must signal an issue and produce no accepted value.

Revalidate every submission against the server's own schema because clients
can bypass forms. When fields or optionality differ, derive one contract
from the other or, preferably, both from one shared schema so changes
reach both.

## Validating Configuration

Parse once in one startup module and import the checked settings elsewhere.
Stop startup with a fixed configuration error on invalid required settings.
Honor each optional setting's documented fallback. Prefer running the same
validation at build time to catch a broken deployment earlier.

Separate public and secret schemas. Client code may reference only the
public one. Never log or report the parsed object because it aggregates
secrets. Prefer an approved schema label for the failing setting.
