---
type: Specification
title: "GitHub status in the window"
description: "When does the window subscribe to GitHub and what can its indicators establish?"
---

# GitHub status in the window

While the main window is shown and not minimized, the session opens a second
connection to the agent and holds the `github` subscription on it, renewing it every
30 s and subscribing again when the agent answers `not_subscribed`. Hiding or
minimizing the window closes that connection, which ends the subscription, so the
agent collects GitHub display status only while someone can see the answer; [GitHub status](../core/github-status.md#github-status)
owns the topic and what the agent does with it. The app tells the session when the
window is shown, hidden, minimized or restored, from the window's events and from
every place it shows or hides it.

This is today's app and protocol version 2. In
[protocol version 3](../core/protocol-v3.md#github-status), of which only a
part is built, `github.get` needs no subscription, and a [liveness
rule](../core/protocol-v3.md#liveness) takes the place of the renewal.

Each runner with a registration gets a GitHub column beside its local state, in words
that begin "GitHub:": checking…, offline, idle, running a job, not listed, or not shown
when the agent's value left the runner out for size. A runner reads as checking until
its repository was checked after both the window opened and the runner entered its
current state, so a list read before then never makes it not listed. The window looks a
runner up under its `registered_name` from the snapshot, which on a native macOS pool is
not the name of its job VM, and under its `workload` where a row has none. A runner
waiting for its VM's deletion holds no registration, so it gets no GitHub column, no
GitHub words in its accessible label and no place in the running jobs. While checks are
paused, or GitHub cannot answer for the repository, the last values read since the
runner entered its state stay, marked with their time, even when they were read before
the window opened. A busy runner
whose job is known shows the workflow and job names, cleaned again and cut to 120 code
points, and an Open run link. Open run is an element with the link role that takes Tab
in list order; its accessible name names the job and the runner. It passes the pool
and the runner's name to `open_job`; the session builds the address from the pool's
configured repository and the job's two numbers, and when the runner or its job is
gone nothing opens and the pool says "That job has ended." for a minute. If a focused
Open run goes away with its runner, focus moves to the pool's heading. The agent's
value does not say which runners it left out for size, so while it left any out,
every registered runner it does not list reads "not shown" rather than "not listed".
A word of the topic's open sets this reader does not know reads as checking, or says
nothing on the card.

An organisation pool uses its organisation and runner group to select GitHub
status, then matches the host's runner by name. Its busy runner reads
"Job not shown for organisation runners" and has no Open run link. The session
also refuses a job-page request for an organisation pool, rather than using a
repository entry with the same runner name. Organisation status keeps the same
freshness and held-value rules as repository status.

A pool's card says when job names are hidden or could not be read, and when GitHub
cannot answer for its repository, with the last check's time and when Crewshed tries
again; a token cause W1's card already gives is not said twice, and a repository with
no stored token shows nothing from GitHub. The footer's first line is the request
budget, "not known yet" before any answer, and says when checks are slowed; it is the
footer's only GitHub line. A pause is a warning item of
[the messages region](./window.md#the-windows-page). Three notes of the region, which come
after the configuration's items, say the rest: "GitHub status unavailable: the running agent
does not report it" for an agent without the topic; "GitHub status unavailable for now: the
agent has no room for another subscription", with the line "Asking again every 60 s.", for
one with no room for the subscription, which the window asks again every 60 s; and "GitHub's
state cannot be shown for `<n>` runners: the agent's report is too large" for an oversize
report that left runners out. The full window has no region, so it shows none of the three:
it already says why Crewshed does not control the runners. The summary line counts running
jobs; the menu, the icon and its tooltip do not.

The live region says the running-jobs count with the summary, at most once per 5 s,
and each one-time GitHub announcement once, queued in order and written at least 5 s
after the last write: checks slowing or back to every 15 s, hidden or unreadable job
names, a repository GitHub cannot answer for, and a job that has ended. A pause and the
three notes are said at once by their messages, each once while it shows. The oversize
note, which has no line, is announced as its heading, and is one note whatever the count of
runners it names. The unavailable note, which has none either, is announced as "GitHub
status unavailable: the running agent does not report it.", with a final stop that its
heading lacks. The for-now note is announced as its heading and its line. A message
of the region stands in for a summary that changes in the same update, so the summary is
not said as well. The three notes are about GitHub status, not the runners, so a summary
that changes with one is said after it.

`app/crates/view/tests/view/github.rs` covers the states from a recorded value in
`tests/fixtures/github/`, `app/crates/session/tests/session/github.rs` the
subscription's lifecycle and Open run's address, `tests/frontend/github.test.mjs` the
column, the link's Tab stop, name and focus move, and `tests/ipc.rs` that showing and
hiding the window opens and ends the subscription and that the opener plugin's own
commands are refused.

The three notes render in the rendering gate on both profiles, at 880 and 480 px, in the
light and dark themes and in forced colours, over the running snapshot, as the states
`github-unavailable`, `github-for-now` and `github-oversize`. `dump_view` builds them with
`--github-feed unavailable`, `--github-feed for-now`, and `--github` with the recorded
`github/running.json` plus `--github-omitted 3`, which names three runners as left out. The region has no
state message there: it holds its heading row and one note. The gate asserts the view's
kind, and that the footer holds no GitHub line in the first two states and the budget line
alone in the third, in the view and on the page, and that the page draws no button or link
for the notes.

The listener items render in the rendering gate on the Windows profile, at 880 and 480 px, in
the light and dark themes and in forced colours, over `on_demand.json` with the recorded
`github/running.json`, as the state `listener-items`, which `dump_view` builds with `--github`.
The region has no state message there: it holds its heading row and three `not_listening`
items, which the gate asserts in the view and on the page, with the context line of the Windows
calm state. Only at 880 px in the light theme, without forced colours, does it compare the page's
item that has a link with the view's heading, lines and Show the token, and press the link from
the keyboard: it asserts that the Tokens tab is selected, that only the Tokens panel shows, that
focus is on `row:owner/app:primary`, and that the action has a 3 px solid focus ring with an
offset of 2 px, inside the list's view, then measures the state after the jump.

## On-Demand Pools in the Window

A pool with `scale_set` adds a text line to its existing card:
"On demand · `<scale set>` · `<listener state>`". While listening with the window
subscribed to `github`, it adds "`<n>` assigned" from that pool's `scale_sets`
entry. The assigned, running and registered-idle counts come from the listener's
existing session statistics; showing them makes no extra display request. The
entry can exist without a repository display entry, and an unanswered initial
session is not a measured zero. The `repositories` and `budget` scopes keep their
existing meanings. The window's count of runners up leaves an on-demand pool's runners
out, and the summary line says how many of them run: see
[the count rule](./window.md#the-icons-click-menu-and-tooltip). A listener that is not
listening also shows in the phrase, the summary line and the icon's glyph, by the pool's
name or in a count; on a host with only on-demand pools the listeners are what the
heading and the phrase count, as `1 of 2 on-demand pools listening`.

A listener that is not listening for a stated cause also has one warning item in the Messages
region, headed "`<pool>` is not listening", and a pool has at most one. The causes are the
listener's states `rejected`, `store_error` and `another_listener`; a listener that is listening,
backing off or stopped, or in a state this reader does not know, has none:

| Cause                                                                 | Line                                                                              | Link           |
| --------------------------------------------------------------------- | --------------------------------------------------------------------------------- | -------------- |
| Rejected, with HTTP status 401 or 403: GitHub refused the token       | "GitHub refused its token. Replace it on Tokens."                                 | Show the token |
| Store error: the token store failed                                   | "The token store failed: `<kind>` · code `<code>`. Replace its token on Tokens."  | Show the token |
| Another listener holds the scale set                                  | "Another listener holds its scale set, for example Crewshed on another computer." | none           |
| Rejected with any other status or none: GitHub rejected the scale set | "GitHub rejected its scale set: `<detail>`."                                      | none           |

A store error says what the agent's reason says: the Tokens row's words for "the token store failed"
or "no token store" and then "Replace its token on Tokens."; "It has no token. Set it on Tokens." for
"no token"; "Its token is stored but could not be read. Replace it on Tokens." for the token the
agent knows is stored; and for any other reason the store's kind and code, as the table says, or
"The token store failed." with neither. Each carries Show the token.

The two statuses are the only ones `scaleset/transport.rs` maps to a refusal of the token. The
detail of a rejected scale set is the one the card shows beside its state, as the agent words it,
with a full stop added where it has none. The Tokens row's words for a failed store are such as
"The token store failed: access was refused (kind access_refused, code 5).". Show the token
selects the Tokens tab and moves focus to the action of the row of the pool's token, the
repository's or, for an organisation pool, the organisation's. The card keeps its state word and
detail beside the item, and the card's announcement is what says the change in the live region, so
the item has none: it does not stand for the summary that changes with it. A stale window keeps
the item, as it keeps the card's state. `tests/view/listener_items.rs` pins the causes, the
words on both hosts, the links and the announcements, and
`tests/frontend/listener-jump-page.test.mjs` the jump.

The listener states are listening, another listener, rejected, store error,
backing off and stopped. The card shows the applicable non-secret reason, HTTP
status, refused host, or token-store error kind and code; a status or host the
reason already names is not added a second time. The state word is the plain
"Rejected", because the reason says whether GitHub or Crewshed refused the pool.
The view draws the line for any snapshot that carries `on_demand`, whatever the
host, so a Mac window draws it for a Linux pool with `scale_set` in the same words.
A Mac window shows none for a native macOS pool, because the Mac agent's
configuration check rejects `scale_set` there, not because the view tests the host.
A label mismatch says
"scale-set label mismatch", without inventing an HTTP status. Incomplete cleanup
keeps the exact pending non-secret runner identities visible; a stopped container
is not evidence that GitHub has removed the registration. Listener-state changes
use the existing status announcements without moving focus. The item adds no layout
or control beyond the Messages region's.

The listener belongs to the resident agent, not the window's display connection.
Hiding or minimizing the window ends display collection but jobs still start.
**Stop all runners**, **Start all runners**, **Quit Crewshed** and update drain retain their existing
lifecycle behavior. [On-demand pools](../core/on-demand-pools.md) owns admission,
failures, token refresh and cleanup, and
[Configure Windows runner pools](../runner-hosts/windows-pools.md#on-demand-pools-in-the-resident-agent)
and
[Configure Mac runner pools](../runner-hosts/mac-pools.md#on-demand-pools-in-the-resident-agent)
give the operator setup, and
[Removing an Unwanted Scale Set](../runner-hosts/windows-pools.md#removing-an-unwanted-scale-set)
the manual scale-set deletion, which is the same on both hosts.

This section describes the implementation contract, not a live product
verification result. Native-Windows rendering of every listener state, its status
announcement and hidden-window job delivery remain unverified here, and so does
every Mac on-demand state on a real Mac with Tart. The Mac window draws the line
from the same view code and fixtures, tested on any operating system with the Mac's
words; it adds no Mac layout, control or view, and changes no Mac always-on pool.
A native macOS pool cannot be on-demand.
