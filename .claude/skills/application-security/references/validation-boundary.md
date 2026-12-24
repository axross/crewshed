# The Validation Boundary

## The One-Parse Boundary

Locate the crossing before choosing a consumer. Treat incoming data as
`unknown`, never `any` or an asserted shape. Never rely on a type brand
for runtime proof. It has no runtime representation and cannot survive
serialization. Put the schema and parse in the boundary module.
Derive the checked contract from the schema so a second declaration cannot drift.

JSON shape checks cannot decode text. Decode first and validate the result.
Parse a response in its repository, query or mutation function, parameters
and bodies in the handler, and stored data on both read and write in its converter. Also check
`JSON.parse` results, deep links, queue messages, environment values and
model completions on arrival. Prefer parsing real-service fixtures in the test helper.
Prefer a separate outgoing schema for sent requests and written documents.

Never reparse checked values, component props, internal function arguments
or internally produced, statically checked data, even in a render or item
loop or after narrowing on a checked discriminator. Prefer removing a check with no identifiable untrusted source.
Parse a collection once as a whole.

## Combining Validators

Justify a second validator by a concrete missing capability such as parsing
a specialized format. Convert at one point to one error and type contract.
Treat the other validator's result as unknown unless its checks establish
the needed shape. Prefer a shared interface for interchangeable validators.

## Asynchronous Parsing

Await promises and parse their resolved values. Audit all existing callers before composing asynchronous checks. Use
asynchronous parsing everywhere, including tests, when even a nested check
or transformation is asynchronous. Otherwise synchronous callers can fail
before returning a validation result.

## Throwing or Returning

Use an explicit result when the caller branches. Test its success tag
before choosing data or error. Never catch and swallow a thrown parse.
Throw only into a boundary that handles it. Prefer results for uncontrolled
producers or where exceptions could escape reporting policy.

Keep documented quiet probes quiet. If only `trace` enables a selector,
all other values including absence leave it off without a log, warning or
capture when the contract says so. Unexpected failures need a domain error
or typed outcome at entry that preserves recovery. Prefer remapping in the same boundary module.
Return a bounded failure to the responsible caller for corrupt required
state even when recovery succeeds. Preserve a fixed classification for
authorized investigation or, without that channel, the responsible caller.
Bound the detail count and use a finite schema vocabulary for labels and
reasons. For a dictionary, map only the first issue's first segment to
`entries` if it matches that key. Otherwise use `response` or omit it.

## What a Failure Records

Never log, warn or capture quiet probes. Return typed failure for corrupt required data. Report only approved operation and reason codes and a bounded
count of schema labels. Exclude keys, terms, IDs, values, messages, flattened errors
and full issues. Formatted paths can leak keys. Map only the first issue's
known `entries` prefix to `entries`, else use `response` or omit it.

Prefer stable API errors and codes over localized text. Preserve nesting
for forms needing it. Prefer actionable field corrections. Use product
translations where localized. Use verbose output only for local synthetic tests.

## Testing the Boundary

Test authored choices, leaving built-in checks to the library. Use observed
payloads when available. Never rely primarily on schema-generated fixtures,
which assume the contract is right. Prefer variants of one observed input,
with generated cases for additional consumer coverage. Validate real-service
fixtures in the helper. Preserve production checks, transforms and output
identity by deriving shared fixtures from the production schema or parsing
through it. Prefer a separate fixture vocabulary only for an injected
recognizer, retaining shared constraints and domain identity.

Feed raw invalid data as unknown and assert rejection by the success tag
or expected throw. Prefer a path or code over localized text. Pair every
relaxation with a neighboring case that must still fail.

## Sensitive Errors

Never enable input reporting, attach input to issues or interpolate
failed values at credential, payment or personal-data boundaries.
Never include a rejected value in a client or tracker message.
Project sensitive issues separately for each recipient, including local
logs. Even a formatted path can expose a private key. Use only authorized,
bounded schema labels and fixed reasons. Prefer fixed corrections on
known form fields.

## Shared Constraints

Keep schemas beside their boundary.
Define each shared primitive once in a common module and compose it.
A fixture may narrow that vocabulary. Reuse field constraints and derive
variants from the base. Recheck every derivation when the base gains a
field because the intended selection may change. Keep wire and domain
names distinct and avoid rebuilding schemas per request or render.

## Result Identity

Never rely on reference identity across a parse. A parser may deep-copy
the input, breaking identity-based caches. Account for copying when
validating large payloads on hot paths.
