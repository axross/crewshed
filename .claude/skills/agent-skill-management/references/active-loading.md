# Verify the active skill

An installer writes files. A host chooses what to discover and load.
A correct copy can coexist with a different active skill of the same
name. Trace each claim to the stage you observed because later stages
can fail independently.

## Separate the observations

First identify the skill's tier. For a distributable skill, record each result
with the evidence that supports it:

| Observation      | Evidence                                                              | Does not prove                     |
| ---------------- | --------------------------------------------------------------------- | ---------------------------------- |
| Installation     | Installer summary and intended files on disk                          | Source agreement or host discovery |
| Source agreement | File comparison against editable source, plus lockfile inspection     | Which source the host selects      |
| Discovery        | Active host catalog and reported origin                               | That the body was loaded           |
| Active loading   | Host load result identifying the selected source and expected content | Another session's state            |

For a repository-local skill, the committed skill root is the editable source.
Record its path and intended content revision directly. Installation and
source-to-installed-copy agreement are not applicable: there is no installer,
separate generated copy, or lockfile entry to check. Discovery and active
loading still need the host evidence in the table; a committed file alone
does not prove that the host selected it.

**Guidelines:**

- MUST report each observation separately, marking failed, unavailable, untested or tier-inapplicable stages.
- MUST identify intended source and content revision before comparing with host selection. Resolve symlinks when paths may be aliases.
- MUST use current-session host evidence. A shell inventory or another executor's tools cannot establish this session's state.
- MUST use the host's supported reload or fresh-session route after an authorized refresh. Load the skill and inspect reported origin and expected body. Name and description alone cannot identify a revision.
- MUST report active verification as unavailable if source or content evidence falls short. Say an unexpected or stale skill remains possible.

For example, a source comparison passes for the project installation, but the
host loads a user-level skill of the same name. Installation and source agreement
can pass while active loading is a mismatch. A matching path with an old body
instead indicates stale content; a current file read alone cannot establish
that the session loaded the new body. Two different roots can also supply
identical text. Report the source mismatch independently of the content match.

When an installation correction precedes a comparison of skill revisions,
capture the unchanged reference treatment after resolving the selected source.
Compare the candidate at the same effective installation level, checking each
treatment against its own expected body and applicable references. A change of
selected root during the comparison prevents attributing a difference to a
content revision alone.

When completeness, current retention or another actor's acquisition is in
question, use [actor-local-acquisition.md](./actor-local-acquisition.md).
Native loading remains one observation, not proof that every applicable
reference reached the actor. Direct acquisition can supply required text
without establishing which source the host selected for native loading.

## Diagnose before changing an installation

Reload and precedence mechanisms differ by host. Project operations own their
commands and settings; consult current host documentation and permitted tools
when that guidance is absent. Skill-authoring practices own metadata validity
and the distinction between standard fields and host extensions.

**Guidelines:**

- MUST check same-name candidates and current host precedence before identifying the winner. Directory names cannot tell you priority.
- MUST distinguish disabled compatibility discovery, missing files, broken symlinks, inaccessible sources, invalid metadata and same-name masking. Report the observed cause or missing evidence.
- MUST NOT duplicate a tree or change personal/global skills or compatibility settings just to get discovery working. Diagnose first and get authorization for the needed change.
- MUST route content defects to editable source. With authorization, regenerate only intended managed distributables and inspect generated roots and lock changes. Never patch an installation. Edit local skills at the committed root without installing or recording them in the lockfile.
- MUST keep host-specific reload commands and extension handling out of universal installation requirements. A host's unsupported extension is not by itself evidence that another host's installation should change.
