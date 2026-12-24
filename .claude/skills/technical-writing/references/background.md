# Background

Read [plan-wording.md](./plan-wording.md) first. Its rules apply here too.

Define the need first so a proposed solution cannot silently set scope.

Apply this reference when drafting or reviewing **Background** with its **Assumptions** subsection, before any UI, system-design, or implementation detail. See [assumptions.md](./assumptions.md) when writing that subsection. Sources: [Perforce's PRD guide](https://www.perforce.com/blog/alm/how-write-product-requirements-document-prd), [ProductPlan's problem-statement guide](https://www.productplan.com/learn/guide-to-writing-an-effective-problem-statement), [Intercom's "start with a problem statement"](https://www.intercom.com/blog/how-to-write-problem-statements/), and [GitHub's native mermaid rendering](https://github.blog/developer-skills/github/include-diagrams-markdown-files-mermaid/).

State the circumstances neutrally so another solution can still meet the same need. Bullets make causes easy to scan and links keep the evidence available without burying the problem. Where the renderer supports it, a diagram can reveal a failing data flow, tangled dependency or before/after shape at a glance. GitHub renders Mermaid in issues and Markdown.

**Guidelines:**

- MUST state the circumstances and the problem before any solution, UI, or system-design detail, and keep "how" out of this section.
- SHOULD write Background as a concise bullet list rather than paragraphs.
- SHOULD add a diagram when it clarifies the circumstances better than prose — and skip it when it would only decorate.
- SHOULD ground the problem in the underlying need it serves rather than a literal feature request, so the requirement stays stable if the chosen solution changes.
- SHOULD link out to supporting research or prior discussion rather than inlining it.
