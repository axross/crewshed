# Input Validation

Verify that only parsed input reaches queries, fetches, redirects and rendered pages.

## Build Securely

Define accepted shapes and failure behavior at entry.

- MUST parse every request input (route params, query params, JSON body, form data, headers) through a schema or validation library at the boundary, then use only the parsed result downstream.
- MUST check the runtime shape before coercion. For a scalar query parameter, handle missing and repeated values according to the [failure contract](#failed-parses) before passing a string downstream.
- MUST route an identifier or filter into the data layer's typed/parameterized query interface — never a string-concatenated or template-built query.
- MUST parse a data-layer record through its schema before returning it, so shape drift and non-public fields never reach a consumer.
- MUST validate before node construction or fetch. Require HTTP(S) for incoming web link and fetch URLs beyond `URL.canParse(href)`.
- MUST restrict an upload to an allowlisted MIME type and size limit and rewrite its filename to a generated safe name (e.g., `${uuid}.${ext}`).

## Route Inputs (params, query params)

Callers choose the route and query values in a request. A static type assertion leaves the runtime value untouched.

- MUST flag Critical if a route or query parameter reaches a data-layer query, a `fetch` URL, or a redirect target without a schema parse or equivalent runtime check for the expected shape.
- MUST flag Major if a boolean query param is coerced via a truthy check (`if (query.flag)`) instead of value comparison (`query.flag === "true"`). `?flag=false` is nonempty.
- MUST flag Critical if a dynamic segment (e.g., an identifier path param) is passed into an equality filter without ensuring it is a string. An array value can bypass an equals filter.

**Example:** Validate all occurrences of `q` as a one-string tuple. In a project using Valibot, [`strictTuple`](https://valibot.dev/api/strictTuple/) rejects extra items.

```jsx
import { renderToStaticMarkup } from "react-dom/server";
import * as v from "valibot";

const SearchTermOccurrences = v.strictTuple([v.string()]);

function handleSearch(request) {
  const { searchParams } = new URL(request.url);
  const result = v.safeParse(SearchTermOccurrences, searchParams.getAll("q"));
  if (!result.success) {
    return new Response("Expected one search term.", { status: 400 });
  }
  const [term] = result.output;
  return new Response(renderToStaticMarkup(<p>{term}</p>), {
    headers: { "Content-Type": "text/html; charset=utf-8" },
  });
}
```

`?q=A%26B%20%3C%20C` supplies one string, `A&B < C`. The JSX child displays those characters as literal text. A missing or repeated `q` returns the fixed message before any input reaches the [HTML text sink](./injection-and-output-encoding.md#text-and-html-sinks).

## Server Actions and Request Handlers

Any client can bypass a form. Validate every submission against the server's schema.

- MUST flag Critical if a new request handler reads a JSON body, form data, or the request URL without a schema (or equivalent runtime check) validating the parsed shape before use.
- MUST flag Critical if a new server-side callable invoked from the client accepts arguments without runtime validation, regardless of static types.
- MUST flag Major if a request handler or server-side callable returns data-layer records directly without first parsing them through the appropriate schema. Direct return leaks fields the consumer did not request and may include non-public fields.

## Data Layer

Migrations, older writes and manual edits invalidate static assumptions.

- MUST flag Critical if a new data-access function does not run a schema `parse(…)` or `safeParse(…)` on the result before returning. The project's pattern is to define a schema transform per record shape and parse before return.
- MUST flag Critical if a data-layer query filter is built by string concatenation, template literal, or anything other than the data layer's typed/parameterized query interface. Untrusted filter keys can enable injection even behind typed interfaces.

## Failed Parses

Keep an optional selector quiet when absence or malformed input means “off”. Return typed failure for corrupt required data even with fallback.

- MUST judge a quiet default or rejection against the input contract. Flag a Major if unexpected corruption is discarded before a fixed classification reaches an authorized investigation channel or, when none is available, the responsible caller as a typed failure.
- MUST inspect a failure diagnostic for a bounded set of schema-owned path labels and fixed operation and reason codes, such as `load_profile` and `invalid_record`. Flag raw identifiers, dynamic keys, input values, issue messages, flattened errors or an unbounded list of labels.
- MUST verify that an unreadable consent policy keeps forwarding disabled while preserving application recovery. The policy failure can reach an independently authorized local channel or the responsible caller as a typed `consent_unreadable` result. Check [diagnostic destinations](./privacy-and-exposure.md#diagnostic-destinations) before approving attached error context.

## Rendering Pipeline Inputs

When a change feeds authored content into a renderer that parses markup or custom nodes, check its source even if the pipeline itself is unchanged.

- MUST flag Critical if a new code path passes user-supplied content into the rendering pipeline without going through the sanctioned content loader (which loads from the trusted data layer, never the filesystem or arbitrary HTTP). The pipeline assumes its input came from the trusted source.
- MUST flag Major if a new custom render node or transform reads attribute values without validating them — the established pattern validates parseable inputs (e.g., `URL.canParse(href)`) before constructing the node.

## File Uploads

Bound upload size and validate MIME type independently of the filename. The server may later serve these bytes.

- MUST flag Critical if a new upload-accepting resource lacks a content-type (MIME) filter when the resource accepts user-uploaded files. The established pattern restricts accepted types — match it.
- MUST flag Major if a new upload resource does not enforce filename sanitization. The established upload hooks rewrite the uploaded filename to a generated, safe name (e.g., `${uuid}.${ext}`) — match the pattern.
