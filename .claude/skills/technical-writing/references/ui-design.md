# UI Design Section Framing

Read [plan-wording.md](./plan-wording.md) first. Its rules apply here too.

The default view hides failure and recovery.

Apply this reference when drafting or reviewing the **UI design** section of a spec — nested under Functional requirements — covering hierarchy, interaction states, accessibility intent, responsive behavior, and copy constraints, described in spec terms, not implementation. Sourced from PRD/design-spec practice, design-system precedent, and accessibility standards: [Shape Up's breadboarding](https://basecamp.com/shapeup/1.3-chapter-04), [Shopify Polaris on interaction states](https://polaris-react.shopify.com/design/interaction-states), [Material Design 3 on states](https://m3.material.io/foundations/interaction/states/applying-states), [NN/g on empty states](https://www.nngroup.com/articles/empty-state-interface-design/) and [error messages](https://www.nngroup.com/articles/error-message-guidelines/), [W3C WCAG 2.2](https://www.w3.org/TR/WCAG22/), [GOV.UK's accessibility acceptance criteria practice](https://insidegovuk.blog.gov.uk/2018/01/24/improving-accessibility-with-accessibility-acceptance-criteria/), and [A List Apart on responsive design](https://alistapart.com/article/responsive-web-design/). The implementation mechanics for these same concerns — component structure, CSS, ARIA markup — stay with your project's own UI and component conventions; this reference owns only how to _describe_ them in a spec. See [sections.md](./sections.md#ui-design) when deciding whether the plan needs the section.

## Level of Detail

Match detail to risk and complexity as in Google’s design docs. Shape Up’s deliberately coarse “fat marker sketch” leaves room for design and engineering judgment.

**Guidelines:**

- SHOULD keep the section at wireframe/breadboard fidelity — places, affordances, and flow — rather than pixel-perfect mockup description.
- SHOULD link an existing wireframe or prototype instead of describing layout in prose when one exists, since a picture resolves ambiguity paragraphs cannot.

## Design Record and Linked Design Artifacts

After reviewing wireframes, mockups or a prototype before build, preserve the options, choice and artifacts together in UI design. A living link avoids a stale paraphrase. An inline description or checked-in image keeps the decision understandable to readers without tool access.

**Guidelines:**

- SHOULD record, when a design-exploration step ran, the options considered and the one chosen, with links to the design artifacts, so the decision survives in the spec.
- SHOULD reference a living design source (the design tool, a checked-in image) rather than paraphrasing the visual in prose alone.
- SHOULD keep an inline description or embedded image as a fallback so the record stays legible without opening an external tool.

## State Before Mechanics

Describe what the surface conveys. A reader can judge which content takes priority without knowing the components, classes or markup the project uses to convey it.

**Guidelines:**

- MUST describe hierarchy and content priority in spec-level terms (primary/secondary/optional), per [Beneficiary Framing](./plan-wording.md#beneficiary-framing).
- MUST NOT prescribe a specific CSS property or class name; those belong to the implementation.
- SHOULD state layout intent as relationships between elements (e.g., "the confirmation sits below the primary action") rather than pixel positions.

## Interaction States

Users need to know what an action will do and whether it worked. Polaris pairs each state with a signifier and gives keyboard focus the same feedback as hover. Material Design treats hover, focus and pressed separately and excludes disabled controls from hover and focus responses in its model. NN/g finds people tolerate waits better with visible feedback. Specify loading whenever an action could take more than about a second. Explain an empty state and offer a next action. Make errors visible, precise, constructive and free of blame.

Disabled activation and keyboard focusability are separate. Native disabled semantics can remove keyboard focus, while some composite widgets intentionally keep disabled items focusable ([WAI-ARIA keyboard-interface practice](https://www.w3.org/WAI/ARIA/apg/practices/keyboard-interface/#focusabilityofdisabledcontrols)). Both block activation; any actual retained focus stays visible. For detailed interaction and visible-focus design, consult the applicable design capability when available; otherwise the spec-level outcomes below remain sufficient.

**Guidelines:**

- MUST enumerate, for any new or changed interactive element, its default, disabled (if applicable), loading (if it triggers an async action), error (if it can fail), and empty (if it can be data-less) states.
- MUST specify that applicable hover behavior also applies to keyboard focus.
- MUST describe disabled activation and focusability separately, not merely visually muted states: activation stays blocked; focusability follows native semantics or the widget's keyboard model, with any actual retained focus visibly indicated.
- MUST state what the user sees and what action resolves an error or empty state, not just that the condition exists.
- SHOULD state an expected feedback threshold for loading states (e.g., "show a loading indicator if the action can take longer than ~1s").

## Accessibility Intent

A generic “must meet WCAG” is easy to skip. GOV.UK links the relevant WCAG rule to a specific test. For example, check for a visible keyboard focus indicator (SC 2.4.7) or reflow without loss of content or functionality or a need for two-dimensional scrolling (SC 1.4.10).

**Guidelines:**

- MUST state accessibility intent as testable, outcome-level criteria referencing specific WCAG success criteria (e.g., "meets 2.4.7 Focus Visible") rather than a blanket "must be accessible."
- SHOULD describe keyboard and screen-reader expectations as user-observable behavior (visible focus indicator, logical tab order, meaningful state announcement on change), deferring specific ARIA attribute choices to the implementation and the [W3C ARIA Authoring Practices Guide](https://www.w3.org/WAI/ARIA/apg/).
- SHOULD scope accessibility criteria to the specific interaction being changed rather than restating all of WCAG.

## Responsive Behavior Intent

Content can stop fitting at different widths on the same device. Define ranges by where the layout breaks and preserve WCAG reflow at narrow widths and high zoom.

**Guidelines:**

- MUST state responsive intent in terms of content/layout behavior (what reflows, reorders, collapses, or hides) at defined viewport ranges, not fixed device names or pixel values.
- MUST NOT permit a layout that requires two-dimensional scrolling at narrow viewports or high zoom.

## Copy and Microcopy Constraints

Use purpose-accurate draft copy to judge fit, tone and comprehension. Polished placeholders can be mistaken for approved strings. Keep durable voice and tone rules in a separate style guide the spec can reference.

**Guidelines:**

- SHOULD include realistic-length "intent text" for any string whose length or tone affects layout or comprehension, rather than Lorem ipsum or a fully polished final string.
- SHOULD defer final microcopy wordsmithing (exact final strings, tone polish) to implementation or a linked content style guide rather than authoring it inline in the spec.
