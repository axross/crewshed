# Agent entry-file contract

When writing or auditing an always-loaded project entry file, separate
the project's routes, values and people from reusable rules. Copying a
rule here can leave it in force after its owner changes it. Point to
the loaded skill instead, by name and any topic, as `agent-skill-authoring`'s
cross-referencing rules set out. Each project supplies the values for the
placeholders below so agents know which local decisions apply before
they act.

## What an entry file carries

An entry file carries six items. Items 2 to 6 have canonical lines below with
placeholders; item 1 is project-specific, so it has none. Items 3
to 5 form one passage.

**Example:**

> 2a. Load `<conduct capability>` first in every top-level run, including read-only questions; load `<development capability>` for project work.
>
> 2b. MUST read `[README](<link>)` and the setup guide it links before project commands; read `[<doc index>](<link>)` when a task depends on project terminology, concepts or past decisions.
>
> 3\. This repository's agent-comment marker is `<marker>`.
>
> 4\. Its default branch is `<default branch>`, which agents never push to (`<delivery-defaults topic>` in `<change-loop capability>`);
>
> 5\. merging is left to `<merging human>`.
>
> 6\. This file is the maintainer's standing request that every change run delegate as `<delegation topic>` in `<actor-orchestration capability>` sets out; the matrix grants no authorization.

The agent-comment marker is the fixed string labeling agent comments. The
actor-orchestration capability's delegation matrix splits work between driver
and delegates. The `<conduct capability>` is the project's baseline for
uncertainty, asking and reporting; the `<development capability>`, for project
work; a project without one omits that clause.

**Guidelines:**

- MUST carry every item, except as the absent-owner bullet below provides: 1, routing to the project's capabilities by task; 2, the bootstrap order; 3, the agent-comment marker; 4, the default branch with the push rule as a deferring clause; 5, the merging human; 6, for change runs, the delegation standing request.
- MAY add project detail to a canonical line, and MUST keep each of its elements.
- MAY omit the conduct or development clause where that capability is absent. MUST state the default-branch rule plainly when the change-loop capability is absent. MUST omit the delegation standing request when the actor-orchestration capability is absent.
- MUST NOT otherwise restate in the entry file a rule that a loaded skill owns; route to the capability instead.
- MUST NOT link to a skill or its files; they can move.

## What every session pays for

A host loads the entry files that apply at launch into every session, whatever
the task. Claude Code also
[expands their `@` imports then](https://code.claude.com/docs/en/memory), so
moving text into an import saves nothing. To judge a whole file, consult
`agent-skill-authoring` ("Progressive Disclosure") on tree-shaking. Without that
skill, apply the rules below and report a case they leave open.

These rules cover the project's own text. A rule that a loaded skill owns stays
with that skill, and a recorded exception to it goes where
[Changes to installed rules](./installed-rule-changes.md#distinguish-addition-exception-and-proposal)
says.

**Guidelines:**

- MUST keep in the entry file, whether already there or being added, the items listed above, text every session needs and any rule whose neglect could do harm before a reader reaches the text it would move to. Saving a load is no reason to put them elsewhere.
- MUST also keep text on a subject there, whether already there or being added, when all of it together is about as short as the line that would replace it, unless a document the file already routes to covers that subject.
- MUST put any other added text that only some tasks need, such as a rule, command or background, into a document, an existing repository-local skill that owns the subject, or a scoped instruction file. MUST leave a line that says when to read it, unless every host the project uses loads it before that work.
- MUST, when the entry file already holds a section on the subject of the text you put elsewhere, move the rest of that section with it, except what the rules above keep in the entry file and what some of its readers would not receive in the new place, and say so in the report, since a reader who finds half a subject may not look for the rest.
- MUST place other existing text that only some tasks need by these same rules, with a line that says when to read it, when the task is to trim the file. Saving a load is no reason to delete text. When the task is not to trim, report it and leave it, since a restructuring needs its own agreement.
