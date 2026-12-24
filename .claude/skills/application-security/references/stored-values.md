# Stored Values

## Stored and Domain Shapes

Use separate schemas when names, types or nullability differ. Prefer
distinct names in one module. Check driver classes by instance and keep
those checks on the stored side. Convert wrappers such as timestamps at
the boundary so domain code stays independent of the driver.

## Paired Reads and Writes

Define both halves together and validate both. An unchecked write can
create a record the next read rejects. Test the round trip through the
actual pair, including fields intentionally lost.

Derive create and update schemas from the base. Omit store-assigned
fields on creation. Validate partial writes
against the editable subset. Prefer explicit create sentinels to casts
because the store may fill in a value only on write.

## Query Variation

Match each schema to fields actually selected. Document the corresponding
query. Never make everything optional to cover depth, draft or locale
differences. Normalize known variants at entry using a union and conversion,
such as an identifier or expanded record. Prefer allowing drafts and
autosaves to omit a published-only requirement and add a regression test.

For open variation, guard structure or project an allowlist. Projection
alone gives no shape guarantee.

## Generated Shapes

Derive separately from generated schemas without editing them. They describe
storage alone. Supply the domain model and transformation and prefer adding
missing formats, identifier constraints and cross-field rules by derivation.
