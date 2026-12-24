# Diagrams and Captions

**Review:** raise a finding where a diagram carries meaning the prose never states.

## Diagrams

Use a flowchart here because the request path branches when AuthService checks whether a request is valid.

**Example:**

_How AuthService routes valid and invalid requests_

```mermaid
flowchart LR
    Client -->|request| AuthService
    AuthService -->|valid| API
    AuthService -->|invalid| Reject
```

AuthService forwards a valid request from the client to the API and rejects an invalid request.

**Guidelines:**

- MUST author diagrams in [Mermaid](https://mermaid.ai/open-source/intro/) using fenced code blocks that open with ` ```mermaid ` so renderers display the figure and reviewers can edit its source alongside the prose.
- SHOULD match the diagram type to the task — use `flowchart` for control or data flow, `sequenceDiagram` for message order across components, `stateDiagram-v2` for lifecycle transitions, `erDiagram` for data modeling, `classDiagram` for type hierarchies, and `gantt` for project schedules.
- SHOULD keep each diagram focused on one idea — a Mermaid diagram with >~15 nodes or crossed edges is unreadable; split into two diagrams or move detail into prose.
- SHOULD use the same vocabulary in node and edge labels as the surrounding prose; a diagram that names a component `AuthSvc` while the text calls it `auth-service` forces the reader to translate.
- MUST NOT rely on Mermaid styling (colors, themes) to carry meaning the text does not also state (see [accessibility.md](./accessibility.md), for color and alt text across a document).
- SHOULD replace a raster image (PNG, JPG) of a conceptual diagram with a Mermaid source; reserve raster images for screenshots of real UIs, photos, or hand-drawn sketches that genuinely cannot be expressed as code.
- MUST commit the source file alongside the exported image when a diagram tool other than Mermaid is genuinely required (e.g., Excalidraw, draw.io), so the diagram remains editable.

## Figure and Table Captions

A caption describes what the reader is looking at, not what the writer drew, and should stand on its own so a reader who reads only the caption understands the figure's point. Images need alt text for screen readers and load failures, and Mermaid diagrams need a paired prose summary for readers who skim without rendering.

**Good Examples:**

> "Request flow during a cache miss" describes what the reader is looking at, rather than "Diagram 1".

**Guidelines:**

- SHOULD give a figure or table a short caption that describes what the reader is looking at, not what the writer drew.
- SHOULD make captions self-contained — a reader who reads only the caption SHOULD understand the figure's point.
- MUST include alt text on an image describing the content for screen readers and for cases where the image fails to load; a chart's alt text describes the trend and the takeaway, not the visual style.
- SHOULD pair a Mermaid diagram with a caption and a one-sentence prose summary of its point — readers who skim the prose without rendering the diagram still need the takeaway, and the summary doubles as the diagram's accessible description.
- MUST NOT include a decorative-only figure (a stock illustration with no information) in a technical document.

## Alt Text and Color

**Guidelines:**

- SHOULD make alt text describe the information the image conveys, not its appearance.
- MUST NOT rely on color alone to convey meaning; pair it with a label, icon or text marker.

See [accessibility.md](./accessibility.md) when checking a whole document.
