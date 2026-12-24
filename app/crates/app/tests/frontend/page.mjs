// the main window's page loaded over a stand-in for the document and for the app's `invoke` and
// `listen`, with the helpers the page tests read it by. Imported by the tests, never run as one;
// a test file loads the page once, as the first view its `read_view` returns.

import { Element, installDocument } from "./document.mjs";

/** the stand-in does not reflect an `id` attribute as the property the page reads. */
function reflectIds(elements) {
  for (const element of elements()) {
    if (element.getAttribute("role") === "tabpanel") {
      element.id = element.getAttribute("id");
    }
  }
}

/** the text an element shows, its children's included. */
export function text(element) {
  return [element.textContent]
    .concat(
      element.children.map((child) =>
        child instanceof Element ? text(child) : child.text,
      ),
    )
    .join("");
}

export function focusedKey() {
  return document.activeElement?.getAttribute("data-key") ?? null;
}

/**
 * loads the page with `first` as the view it reads first, and returns what the tests read it
 * by: the commands the page called (`calls`, which a test may empty), `show` to hand it
 * another view, `settle`, and the lookups over what it drew.
 */
export async function loadPage(first) {
  let revision = 0;
  const shown = (view) => {
    revision += 1;
    return { revision, announce: [], view };
  };
  const { app } = Object.fromEntries(
    [...installDocument(["app", "live", "layer"])].map(([id, element]) => [
      id,
      element,
    ]),
  );
  const calls = [];
  const handlers = new Map();
  globalThis.window = {
    __TAURI__: {
      core: {
        invoke: (command, args) => {
          calls.push({ command, args });
          return Promise.resolve(command === "read_view" ? shown(first) : null);
        },
      },
      event: {
        listen: (name, handler) => {
          handlers.set(name, handler);
          return Promise.resolve(() => {});
        },
      },
    },
  };
  await import("../../frontend/main.js");

  const settle = async () => {
    for (let turn = 0; turn < 4; turn += 1) {
      await new Promise((resolve) => setTimeout(resolve, 0));
    }
  };
  const elements = () => [...app.descendants()];
  const show = async (view) => {
    handlers.get("marshal:view")({ payload: shown(view) });
    await settle();
    reflectIds(elements);
  };
  await settle();
  reflectIds(elements);
  return {
    calls,
    settle,
    show,
    elements,
    withKey: (key) =>
      elements().find((element) => element.getAttribute("data-key") === key),
    selectedTab: () =>
      elements()
        .find(
          (element) =>
            element.getAttribute("role") === "tab" &&
            element.getAttribute("aria-selected") === "true",
        )
        .getAttribute("data-tab"),
  };
}
