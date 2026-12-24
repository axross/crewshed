# Model Output

## Output Contract

Validate tool arguments and model output even under constrained generation. Provider promises
cannot establish the application's contract. Derive field constraints from
the domain schema and prefer just the fields to generate.

Describe every field and relevant units unambiguously because descriptions become instructions.
Prefer specifying the unknown or inapplicable value. Verify descriptions
survive derivation in the emitted JSON Schema.

## Required Keys

Check the provider's documented schema subset and mode at design time.
Where every key is required and unknown means null, use a required nullable
wire field. Convert null to omission only after validation and only where
the domain uses absence. On rejection check the provider's current schema
subset and mode before investigating the prompt. Inspect generated schema directly
because conversion can lose constraints. Allow omission only
where supported and meaningful.

For all generated wire schemas, use the consumer's dialect and input shape
for submissions. Inspect the value of [`additionalProperties`](https://json-schema.org/understanding-json-schema/reference/object#additionalproperties).
`{}` permits any extra value while `false` rejects extras. Presence alone
cannot distinguish them. Prefer representable wire constraints. When a
project-specific representation exists, prefer it over an unconstrained
value. Inspect any loss
and verify it is acceptable before widening a constraint to allow anything.
Prefer regenerating and comparing after schema changes to catch drift.

## Repair

Never patch invalid output to pass. Fail or re-prompt within a fixed
attempt limit, then surface failure. Prefer a bounded correction using only
schema labels and fixed reasons permitted for that provider. Raw issues can
repeat private data.

## Agent-Facing Responses

Apply a response schema or sanitizer to every outgoing agent-facing
document. Allowlist fields so new ones remain private. Prefer a sanitizer
when a fixed schema rejects legitimate draft, locale or depth variation.
Projection does not validate the result.
