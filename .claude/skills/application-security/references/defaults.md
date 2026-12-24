# Optionality and Defaults

## Absent, Null, or Either

Use observed payloads to decide which fields can be missing, null or
either. Mark omission explicitly, even for unknown values. Distinguish
an absent key from one present with `undefined`. Never allow both absence
and null as a general hedge. Narrow when evidence permits.

Normalize mixed null and undefined to one absent value on entry.
Prefer null for serialization because JSON drops undefined properties.

## Defaults and Conversion

Pass a fallback through the same coercion, mutation or transformation as
real input. It must fit the input contract. A default that bypasses parsing
must already satisfy the output contract. Check intended behavior for a
default inside an optional field because it can populate an omitted key.
Prefer a factory for per-parse defaults to avoid shared state.

## Missing or Malformed

Prefer explicit downstream defaults for absence. A fallback for malformed
input can hide producer drift. Never substitute it for a field whose
correctness matters. Distinguish fallback from parsed data wherever
callers depend on the difference.

Keep a documented quiet fallback free of capture. For unexpected drift
preserve a fixed classification for an authorized channel or a typed
failure for the responsible caller. Recovery must not erase corruption.
