# Vocabulary Level — CEFR C1 Ceiling

The [Common European Framework of Reference for Languages (CEFR)](https://www.coe.int/en/web/common-european-framework-reference-languages/level-descriptions) describes language proficiency from A1 through C2. For general English, this guide sets **C1 as the usual ceiling**. Prefer familiar words that the [primary reader](./reader.md) can understand on the first reading. Open that reference when no reader is named yet.

When checking a word, start with the [Oxford 3000 and 5000 word lists](https://www.oxfordlearnersdictionaries.com/about/wordlists/cefr). If the entry is absent, record it as **unlisted** and name the list you checked. If you report a CEFR level, cite an entry that explicitly rates the word in the same sense and part of speech as your sentence. A headword with no rating for that sense leaves the sense ungraded.

For example, suppose you check the Oxford 3000 and find no entry for `ascertain` in “ascertain whether the migration has started.” Record `ascertain — unlisted in the Oxford 3000`. “Find out whether the migration has started” gives the reader the same task in familiar words. In a dashboard guide, keep `CPU utilization` if that is the metric the reader needs to find. The label lets the reader match the instruction to the dashboard even when the list has no entry for it.

**Guidelines:**

- SHOULD prefer a familiar general-English word when it conveys the intended meaning, even if the original falls within the C1 ceiling.
- MUST preserve terms of art when a substitution would lose precision. Examples include `idempotent`, `eventual consistency`, `mutex`, `epoch`, and the technical senses in the table below.
- SHOULD avoid uncommon phrasal verbs and metaphorical idioms (`drill down into`, `roll out`, `iron out`, `shake out`, `walk back`); plain verbs (`investigate`, `release`, `resolve`, `surface`, `revise`) translate cleanly.
- MAY use the common Latin abbreviations `i.e.`, `e.g.`, and `etc.` freely — they are conventional in technical writing and reliably understood by B2/C1 readers. Rarer Latinisms (`ergo`, `ipso facto`, `inter alia`, `qua`) SHOULD be avoided.

**Reference:**

These alternatives are editorial suggestions for general prose. Choose the one that preserves the meaning of the sentence.

| Avoid                           | Prefer (plainer)                           |
| ------------------------------- | ------------------------------------------ |
| `ascertain`                     | `find out`, `confirm`                      |
| `myriad`                        | `many`, `several`                          |
| `exacerbate`                    | `make worse`                               |
| `henceforth`, `heretofore`      | `from now on`, `until now`                 |
| `tantamount to`                 | `the same as`, `equal to`                  |
| `ostensibly`                    | `apparently`, `seemingly`                  |
| `aforementioned`                | `earlier`, `the previous` (or repeat noun) |
| `egregious`                     | `very bad`, `serious`                      |
| `panacea`                       | `complete fix`, `cure-all`                 |
| `quintessential`                | `typical`, `classic`                       |
| `esoteric`                      | `obscure`, `specialized`                   |
| `vis-à-vis`                     | `compared to`, `in relation to`            |
| `leverage` (verb)               | `use`, `take advantage of`                 |
| `plethora`                      | `many`                                     |
| `endeavor` / `endeavour` (noun) | `effort`, `attempt`                        |
| `commence`                      | `start`, `begin`                           |
| `albeit`                        | `although`, `even though`                  |
| `cease`                         | `stop`, `end`                              |
| `endeavor` / `endeavour` (verb) | `try`                                      |
| `notwithstanding`               | `despite`, `even so`                       |

**Terms of art.** Keep these terms when the document uses the technical sense shown.

| Term of art                | The technical sense that a synonym loses                                                  |
| -------------------------- | ----------------------------------------------------------------------------------------- |
| `terminate`, `termination` | `SIGTERM`; terminating a process, connection, or instance; a loop's termination condition |
| `initiate`                 | Initiating a connection, a handshake, or a transaction                                    |
| `paradigm`                 | Programming paradigm — imperative, functional, object-oriented                            |
| `utilize`, `utilization`   | CPU, memory, and resource utilization                                                     |
| `obfuscate`, `obfuscation` | The deliberately unreadable output of a minifier or packer                                |
| `ubiquitous`               | Ubiquitous Language in Domain-Driven Design; ubiquitous computing                         |
| `manifold`                 | The geometric object in mathematics and machine learning                                  |
| `circumvent`               | Circumventing a security control, in security and threat-model writing                    |

Two further words — `cumbersome` and `facilitate` — are **not** terms of art, but they appear often enough in ordinary engineering prose that a B2/C1 reader does not stumble on either. Neither is worth flagging. This list is not closed: when a word carries a precise meaning in the document's own domain, exempt it and move on rather than reaching for a synonym.

**Bad Examples:**

> Ascertain whether the migration has commenced before you cut over.

> The legacy adapter, albeit slow, still runs on a myriad of hosts.

> Notwithstanding the aforementioned caveats, the change is tantamount to a rewrite.

**Good Examples:**

> Check whether the migration has started before you cut over.

> The legacy adapter is slow, but it still runs on many hosts.

> Despite the earlier caveats, the change is effectively a rewrite.
