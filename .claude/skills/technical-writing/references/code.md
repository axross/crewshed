# Code Examples and Inline Formatting

**Review:** raise a finding where an example cannot run.

## Code Examples

For a runnable example, include the input and the call that produces the result. Readers can then try the example and compare their output.

**Good Example:**

> Run this code with Python 3 to read the port from a service URL:
>
> ```python
> from urllib.parse import urlsplit
>
> endpoint = "https://api.example.com:8443/orders"
> print(urlsplit(endpoint).port)
> ```
>
> The script prints `8443`, the port specified in the URL.

**Bad Example:**

> This version adds logging and gives the function and its argument placeholder names:
>
> ```python
> import logging
> from urllib.parse import urlsplit
>
> def foo(bar):
>     logging.info("Parsing URL")
>     return urlsplit(bar).port
>
> print(foo("https://api.example.com:8443/orders"))
> ```
>
> It prints the same port. The extra function hides the parsing call a reader needs.

**Guidelines:**

- MUST keep code examples minimal — show only what illustrates the point; cut imports, scaffolding, and unrelated logic that is not load-bearing.
- SHOULD make examples runnable as written when possible; a snippet that requires the reader to invent missing context teaches less than a complete-but-small one.
- SHOULD use realistic names (`order_id`, `connection_pool`) over `foo`, `bar`, `baz`; placeholder names obscure which positions are user-controllable.
- SHOULD precede a code block with a sentence stating what it shows and follow it with a sentence interpreting the result or pointing out the salient line.
- SHOULD break long examples (>~30 lines) into stepwise blocks with prose between them, or move them to a linked file / repo with the document showing only the salient excerpt.
- MUST test or otherwise verify examples before publication; an example with a typo or stale API call is worse than no example because it actively misleads.

## Inline Formatting

Inline formatting maps meaning to typography: monospace for code and literal values, bold for UI element names, and sparing italics for term introduction or single-word emphasis. The conventions chosen in one section must hold across the whole document.

**Examples:**

> "Click **Save**" formats the UI button label in bold, while `npm install`, `src/index.ts`, and `MAX_RETRIES` are in monospace.

**Guidelines:**

- SHOULD format inline code, file paths, command names, identifiers, and literal values in `monospace` (backticks).
- SHOULD format UI element names (button labels, menu items, tab names) in **bold** when describing user-interface flows.
- SHOULD use _italics_ sparingly, for term introduction or for emphasis on a single word; italicizing whole phrases for emphasis is shouting on a screen.
- MUST NOT mix conventions within a document — if file paths are in code font in section 1, they MUST be in code font in section 7.

## Code Fence Language

**Guidelines:**

- SHOULD declare the language for syntax highlighting in code blocks (` ```ts `, ` ```bash `) — the highlighting helps sighted readers, and the explicit language helps automated tooling.
