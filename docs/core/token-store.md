---
type: Specification
title: "Host token store"
description: "Which credentials can the agent read, replace or remove on Windows and macOS?"
---

# Host token store

**The requests that this page names, such as `token_set`, are those of today's app
and [protocol version 2](./agent-protocol.md#protocol-version-2).** In the
[core service](./core-service.md#what-the-core-owns) design, of which only an idle
core is built, only the core writes tokens, through
[`tokens.set` and `tokens.remove`](./protocol-v3.md#tokens), under the same keys.

## The Token Store

`token_store` is the one place the agent keeps a token. The interface names no
operating system: `get`, `set` and `remove` by a key of one of two kinds, each in
lower case. A repository key is `owner/name`, so `Axross/Crewshed` and
`axross/crewshed` are one token. An organization key is the organization's login
alone, matching the configuration's owner pattern. A repository key always holds one
slash and an organization key none, so the two never collide. `token_set` and
`token_remove` take a repository key only and refuse an organization's login.
A token is trimmed, then refused when it is empty or longer than 1280 UTF-16 code
units, which keeps it inside the Credential Manager's 2560 bytes.

- **Windows.** The Credential Manager of the current user, through
  `windows-native-keyring-store`, as one generic credential per key named
  `app.axross.crewshed:github.com/<owner>/<name>` for a repository, or
  `app.axross.crewshed:github.com/<org>` for an organization, with the token as
  UTF-16 and with local persistence. The crate's default persistence is the enterprise one, which
  roams with the user's profile, so the store asks for the local one.
  `tests/token_store_windows.rs` sets, reads and removes a real credential of each
  kind, a repository's and an organization's, checks its name with `cmdkey`, reads
  its persistence back from the store's `persistence` attribute, round-trips a token of 1280 UTF-16 units and
  a non-ASCII, non-BMP one, and sends a `token_set` through an agent whose store is
  the Credential Manager to a registration; only the Windows CI job runs it. Its tests
  take turns at the Credential Manager, as a precaution, because the crate's upstream
  reports it losing updates under concurrent use. The Windows CI job has intermittently
  seen a miss, where a read right after a successful write returned no value or the
  earlier one; the cause is not established, and
  [#148](https://github.com/axross/runners/issues/148) holds the investigation and the
  probe's result. The tests themselves neither retry a read nor warm the Credential
  Manager up first, since either would hide a miss rather than remove its cause. The
  agent they drive re-reads an answer of no entry, on admission and in the presence
  check (see [Re-reading a Miss](#re-reading-a-miss)), back to back because the agent
  tests set its pause to no wait, so a test that goes through the agent can pass a
  no-entry answer that a read of its own would show.
- **macOS.** The user's login keychain, through `security-framework`, as one generic
  password per key with the service `app.axross.crewshed`. A repository's item has the
  account `github.com/<owner>/<name>` and the label `Crewshed: <owner>/<name>`, and an
  organization's the account `github.com/<org>` and the label
  `Crewshed: <org> (organisation)`; Keychain Access shows the label. Only a
  repository's account has a slash after `github.com/`, so the two kinds never share
  an item. These names are a contract K3, M4, X1 and X2 build on, and change only
  through a revision of M2's plan. The store is the file-based login keychain, the
  default keychain that adds go to, not the data-protection keychain. Setting a token
  deletes any item for the key and adds a new one, so the item trusts the build that
  stored it last; if the add fails after the delete, the key has no token. Removing
  deletes the item, and removing a key without one is not an error. The Keychain
  refuses the store's delete of an item that another build added. Only a store
  told to [replace such an item](#another-builds-item-on-macos) then has `security`
  delete it. The store turns
  the Keychain's user interaction off for as long as it lives, which is the life of
  the agent or the core that uses it, so a call that would need the user fails at once instead of showing a dialog.
  `tests/keychain_store.rs` sets, reads, replaces and removes a real item of each
  kind under a test-only service, checks each label with `security`, and checks that
  removing an organization's token keeps a repository's token of the same owner.
- **Linux.** There is no store. The agent runs with none, every pool is skipped with
  the reason "no token store", a `token_set` is refused as `store_failed`, and the
  agent is stopped for `no_pool_started`.
- **Tests.** An in-memory store, which can be made to fail with each kind of error
  and to answer "no entry" for chosen reads of a key that has a token
  (`script_reads`), and which counts the reads of each key (`reads_of`).

A store failure has a kind, which says what it asks of the caller, and the platform's
own code when it gave one. The kinds are `needs_user`, such as a locked keychain the
user can unlock, `access_refused`, when the item refuses this program, and `other`.
The Credential Manager's failures are all `other`, with the Windows error number in
the code. The Keychain's codes `errSecInteractionNotAllowed` (-25308),
`errSecInteractionRequired` (-25315) and `errSecAuthFailed` (-25293), which a locked
keychain returns, are `needs_user`; `errSecItemNotFound` (-25300) is no token, not a
failure; every other code is `other`, with Apple's code. On macOS 27.2, an item that
another ad-hoc build added returned -25293 to a read and -25244
(`errSecInvalidOwnerEdit`), which is `other`, to a delete. A locked keychain may give
a read the same code, so the words of a read refused as `needs_user` name both causes,
a locked login keychain or another build's item, and the fix: unlock the keychain in
Keychain Access, or enter the token again. In the store as the agent uses it, the
words of a delete refused as `needs_user` do the same and give the command that
deletes the item, `security delete-generic-password -s app.axross.crewshed -a
github.com/<owner>/<name>` (`-a github.com/<org>` for an organisation's item). For
another build's item, entering it again works only once the item is deleted, or with a
store told to replace it. The kind and the code appear in the `store_failed` error
(see Errors), in the reason of a pool skipped because the store failed (`the token
store failed: ... (kind needs_user, code 1312)`), and in the log line of a
registration that failed for the same reason. None of them ever holds a token.

The agent reads a token from the store when a pool is admitted, in the presence check,
again at each registration, and at each GitHub status check, so a `token_set` takes
effect at the next registration and check, and a `token_remove` makes the next
registration fail and its slot back off with "no token". A running job container keeps
the JIT configuration it was started with.

`has_token` in the snapshot is the agent's answer as of the last configuration read, not
a live reading. It is the store's answer, except that a token this process knows is
stored stays stored when its reads miss (see [Re-reading a Miss](#re-reading-a-miss)).
It refreshes only on a configuration read, a `token_set` or a `token_remove`. The
presence check makes that read at each configuration load and committed edit, and Start
all loads the configuration again.

### The Core's Check Entry

At each start the [core service](./core-service.md) checks that the store can be
used: it stores an entry that holds no token, reads it back, as
[Re-reading a Miss](#re-reading-a-miss) describes, and removes it. A core that
cannot do so does not start, and says the kind and the code of the store's
failure.

The entry is that of the repository key `crewshed.store-check/<time>-<process>`,
which no repository has, since an owner's name holds no dot, and its value is
`no token`. On macOS it is the account
`github.com/crewshed.store-check/<time>-<process>` under the service
`app.axross.crewshed`, and on Windows the generic credential
`app.axross.crewshed:github.com/crewshed.store-check/<time>-<process>`. The
removal is also tried when storing failed. A start that is killed between the
two, or whose removal the store refuses, leaves the entry. No later start uses
its name, and it can be deleted by hand.

### Another Build's Item on macOS

The Keychain refuses a program's own delete of an item that another build added,
although `/usr/bin/security` can delete it. What else another build can do depends on
its signature:

- **An ad-hoc build**, such as a rebuilt development one, is also refused a read. An
  update in place reports success and leaves an item that neither build can read.
- **A build that the same team signed under the same identifier**, such as a later
  release, reads and updates the item. In
  [the experiment](https://github.com/axross/crewshed/issues/361#issuecomment-8017315891)
  with signed probes its delete was refused too, with -25244, so a signed build also
  needs what follows to replace or remove a token. A real upgrade was not tried, and is
  left to [#366](https://github.com/axross/crewshed/issues/366).

`KeychainTokenStore::replacing_other_builds` gives a store that can replace and
remove such an item. It is off by default, and only the
[core service](./core-service.md) turns it on: the resident agent uses the store
without it, and behaves as the rest of this page says. No release holds the core
yet.

With it on:

- A removal tries the store's own delete first, until no item is left, since one
  delete takes one item and another keychain in the search list may hold a second.
  Only a refusal with -25244 goes further.
- The store then adds and removes an item that holds no token, under its own service,
  with the label `Crewshed: keychain check` and an account of its own,
  `keychain-check/<process>-<time>-<count>`. A locked keychain is expected to refuse
  the add, and then nothing else runs, because `security` is a process of its own
  whose prompts the store cannot turn off. A program that ends between the two leaves
  this item.
- `/usr/bin/security delete-generic-password` deletes the item by its service and
  account. It gets no input, its output is discarded, and it is killed after 10 s.
  After its exit status 0, or 44 for an item that is already gone, the store's own
  delete runs again in the same way. The removal succeeds only when no item is left.
- A set removes the old item this way, adds the new one and reads it back. A read
  that finds no entry or another value is made again, up to 2 times, 100 ms apart.
- A failure keeps its kind and Apple's code. When the old item cannot be removed,
  nothing is stored, and the words give the `security` command to run. When only the
  check after `security` fails, they say that the old item may already be gone. When
  the old item is gone and the new one cannot be added or read back, the words say
  that no usable token is stored now, and to run `tokens set` again.

`tests/keychain_store.rs` stores an item with a copy of the test binary signed ad
hoc under another identifier, and shows that the store refuses it without this way,
and replaces and removes it with it. Unit tests answer for the system where a real
keychain cannot be made to: a locked keychain, a `security` that fails or does not
end, a failed add and a read back that misses. No real locked keychain has been
tried.

### Re-reading a Miss

The store can answer "no entry" for a token it holds, as the Credential Manager of a
hosted Windows runner did right after a write
([#148](https://github.com/axross/runners/issues/148)). Admission, in every place a pool
is admitted, and the presence check therefore read a miss again, up to 2 times, 100 ms
apart, and stop at the first read that finds the token. The rule is the agent's and the
same on every platform with a store. Pools of every kind, on-demand ones included, are
admitted through the same read. Registration's read, which an on-demand pool's listener
makes before each JIT registration too, and the GitHub status check's read are single
reads, which fail that attempt and read again at their next one. An on-demand pool's
listener also reads the token when it opens its session, renews its credentials and
refreshes its queue. These reads are single too. A miss or a store failure in any of
them shows the pool's `store_error` and the listener waits for Start All, as [Pool-Local
Failures](./on-demand-pools.md#pool-local-failures) says. A read before a JIT
registration shows `store_error` as well, but it fails only that slot's attempt, unless
the registration must also renew the credentials; then the listener waits for Start All
too.

For each key the agent keeps, for the life of the process and apart from the
snapshot's `has_token`, what it has learned: unread, known stored, or read absent. A
miss is read again for a key known stored and for one not read yet, and not for one
read absent. The state changes only by what admission and the presence check read and
by what the agent does to the token itself:

- A read that finds the token makes it known stored. A read that misses, with its
  re-reads, makes an unread key read absent and leaves the others as they were.
- A store error that is not "no entry" is never read again and changes nothing.
- A successful save makes the key known stored. A failed save makes it unread, since
  the macOS store deletes before it adds, and the next read then settles it with one
  sequence of re-reads.
- A successful removal makes it read absent, since absence is then expected. A failed
  removal changes nothing.

The presence check reads each key once per check, however many pools use it, and
admission reads it once for each pool. So a token that was never stored pauses the agent
once per process, at its first read, which at launch is the presence check's, and every
later read of it is a single one. A token deleted outside the agent stays known stored
until the agent restarts or the token is saved again. Nothing prunes the record while
the agent runs, except that a failed save drops its key's entry, so the number of
entries is not bounded;
[Security](../security/local-agent.md#the-agent-keeps-tokens-in-the-operating-systems-store)
accepts that risk on a single-user host.

When a re-read finds the token, the pool is admitted or the presence answer is
"stored" as if the first read had found it, and the log records at info level that the
first read missed and which re-read found it. When the re-reads end without a token
the log records that too. When a token known stored stays missing, the pool is skipped
with its own reason, "the token is stored but could not be read", which the library
exports as `STORED_UNREADABLE` beside `NO_TOKEN`, and which is not a store failure and
does not begin with its words. The presence answer stays "stored", so the app still
shows the token as stored and GitHub status collection keeps its scope; the presence
check warns, naming the repository, and admission's warning is the skip warning with
the new reason. The pool waits as one without a token does, and the next `token_set`
admits it again with the same re-reads. Neither the reason nor the log lines hold a
token.

The pause blocks the agent's one thread, as the store call itself does: admission is
synchronous throughout the agent. It is a field of the agent's construction, so that
the tests, which set it to no wait, never sleep. A stale value, the token from before
a write, is not detected: a re-read after a miss cannot see one.
