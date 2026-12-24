# When a Plan Needs a Section

A design doc's or RFC's order follows [structure.md](./structure.md).

All sections are required unless marked conditional. Give each omission a one-line reason so reviewers can spot gaps. The conditional sections follow, then the closing Open questions section.

## Functional requirements

Two questions decide inclusion. What changes for the user? Does a design decision need a home? Even behavior-preserving work can require System design for intricate mechanics. A self-evident refactor, config move or dependency bump with neither a behavior change nor a design need gains nothing from repeating what already works.

**Guidelines:**

- MUST include the section when the work changes or adds user-observable behavior, **or** when it warrants a nested UI design or System design subsection, so a warranted subsection always has its container.
- MUST omit the section — with a one-line stated reason — only when the change has no observable behavior delta **and** warrants neither subsection (e.g., "omitted: refactor, public behavior unchanged, no design subsection warranted").
- MUST, when the section is present only to host a subsection (no user-observable behavior change — e.g. a mechanics-only refactor that triggers a System design subsection per [System design](#system-design)), state that absence in one line rather than inventing behavior to describe.

## UI design

Include UI design for additions, removals or material changes to a visible surface. A section that shapes no decision wastes attention, as Basecamp argues in “Don't Do Dead Documents”.

**Guidelines:**

- MUST include a UI design section only when the change is view-affected (adds, removes, or materially alters a user-visible surface); MUST NOT include one for non-UI changes (data migrations, internal refactors, config, backend-only logic).

## System design

Either condition calls for **System design** under **Functional requirements**.

- **Architecture.** The change crosses a module, service, or team boundary, or would be expensive to reverse.
- **Mechanics.** A diagram or illustrative snippet makes an intricate mechanism materially clearer than prose alone.

**Example:**

> A small, easily reversible change controls when one form shows validation errors. All state stays inside the form component. Editing a field before its first blur or form submission keeps errors hidden. Blur enables feedback for that field. Submit enables feedback for every field, including untouched ones. Once feedback is enabled, each edit shows the current error or clears it when the field becomes valid. Only the mechanics condition applies. A short transition table keyed by field state and event shows why the same edit can produce different feedback before and after the first blur.

**Guidelines:**

- MUST include System design when either condition holds.
- MUST omit System design and state why when a straightforward change meets neither condition.

## Alternatives considered

**Guidelines:**

- MUST include the Alternatives considered subsection when a plausible competing approach exists; MUST omit it, with a stated reason, when no plausible competitor exists. See [system-design.md](./system-design.md#alternatives-considered) when writing it.

## Non-functional requirements

Include the top-level section whenever technical, architectural or security constraints matter beyond behavior, even without System design.

**Guidelines:**

- MUST omit the section with a stated reason when the change has no meaningful non-functional surface. See [limits.md](./limits.md) when writing it.

## Open questions

**Guidelines:**

- MUST NOT omit the section, even with nothing to ask. The body of a design doc or RFC also ends with it; an appendix may follow. See [assumptions.md](./assumptions.md#open-questions-and-risks) when writing it.
