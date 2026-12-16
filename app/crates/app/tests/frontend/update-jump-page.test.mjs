// the jump of the update items, run with `mise run test:app-frontend`: the view names a link's
// label and its target, and the page follows it. Show Updates selects the Settings tab and moves
// focus to the Updates row of the "Marshal" group, the focus holds when the window is drawn again,
// it asks the app for nothing, and a target the view does not draw leaves focus where it was; the
// page is loaded as it is, over a stand-in for the document and for the app's `invoke` and
// `listen`.

import assert from "node:assert/strict";
import test from "node:test";

import { Element, installDocument } from "./document.mjs";
import { banner, listView, regionOf } from "./view.mjs";

const JUMP = { jump: { tab: "settings", target: "marshal:updates" } };

/** the item of a failed update, with the jump the view gives it. */
function item(lines) {
  return {
    ...banner("update_failed", { tone: "warning" }),
    heading: "The update to 0.4.1 did not install",
    lines,
    link: { label: "Show Updates", opens: JUMP },
  };
}

function marshalRow(term, value, key = null) {
  return { term, value, path: false, note: null, after: [], button: null, key };
}

/** the Settings tab, whose "Marshal" group has an Updates row when `updates` says its lines. */
function settings(updates) {
  return {
    intro: "Settings.",
    unavailable: null,
    reason_in_intro: false,
    groups: [],
    marshal: {
      title: "Marshal",
      rows: [
        marshalRow("Version", "0.4.0"),
        ...(updates ? [marshalRow("Updates", updates, "marshal:updates")] : []),
      ],
    },
    chip: null,
  };
}

function viewOf({ lines, updates = "Not checked yet." }) {
  return listView({
    region: regionOf({
      count: "1 warning",
      items: [item(lines)],
    }),
    settings: settings(updates),
  });
}

let revision = 0;

function shown(view) {
  revision += 1;
  return { revision, announce: [], view };
}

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
        return Promise.resolve(
          command === "read_view"
            ? shown(viewOf({ lines: ["Its installer did not start."] }))
            : null,
        );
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

async function settle() {
  for (let turn = 0; turn < 4; turn += 1) {
    await new Promise((resolve) => setTimeout(resolve, 0));
  }
}

/** the stand-in does not reflect an `id` attribute as the property the page reads. */
function reflectIds() {
  for (const element of elements()) {
    if (element.getAttribute("role") === "tabpanel") {
      element.id = element.getAttribute("id");
    }
  }
}

async function show(view) {
  handlers.get("marshal:view")({ payload: shown(view) });
  await settle();
  reflectIds();
}

function elements() {
  return [...app.descendants()];
}

function withKey(key) {
  return elements().find((element) => element.getAttribute("data-key") === key);
}

function link() {
  return elements().find((element) => element.getAttribute("role") === "link");
}

/** the text an element shows, its children's included. */
function text(element) {
  return [element.textContent]
    .concat(
      element.children.map((child) =>
        child instanceof Element ? text(child) : child.text,
      ),
    )
    .join("");
}

function selectedTab() {
  const tab = elements().find(
    (element) =>
      element.getAttribute("role") === "tab" &&
      element.getAttribute("aria-selected") === "true",
  );
  return tab.getAttribute("data-tab");
}

function visiblePanel() {
  return elements()
    .filter((element) => element.getAttribute("role") === "tabpanel")
    .filter((panel) => !panel.hidden)
    .map((panel) => panel.getAttribute("id"));
}

function focusedKey() {
  return document.activeElement?.getAttribute("data-key") ?? null;
}

await settle();
reflectIds();

test("the item's link is drawn as the view gives it, with a key of its own", () => {
  assert.equal(link().textContent, "Show Updates");
  assert.equal(
    link().getAttribute("data-key"),
    "banner-link:update_failed:The update to 0.4.1 did not install:jump:marshal:updates",
  );
  assert.equal(link().getAttribute("tabindex"), "0");
});

test("the Updates row is a focus target by the key the view gives it, and no other row is", () => {
  const row = withKey("marshal:updates");
  assert.equal(row.getAttribute("tabindex"), "-1");
  assert.deepEqual(
    elements()
      .filter((element) => element.getAttribute("tabindex") === "-1")
      .map((element) => element.getAttribute("data-key"))
      .filter((key) => key?.startsWith("marshal:")),
    ["marshal:updates"],
  );
});

test("a click selects Settings, moves focus to the Updates row and asks the app for nothing", async () => {
  assert.equal(selectedTab(), "pools");
  calls.length = 0;
  link().dispatchEvent({ type: "click" });
  await settle();
  assert.equal(selectedTab(), "settings");
  assert.deepEqual(visiblePanel(), ["panel-settings"]);
  assert.equal(document.activeElement, withKey("marshal:updates"));
  assert.deepEqual(calls, []);
});

test("Enter does the same from another tab", async () => {
  elements()
    .find((element) => element.getAttribute("data-tab") === "tokens")
    .dispatchEvent({ type: "click" });
  assert.equal(selectedTab(), "tokens");
  link().dispatchEvent({
    type: "keydown",
    key: "Enter",
    preventDefault() {},
  });
  await settle();
  assert.equal(selectedTab(), "settings");
  assert.equal(focusedKey(), "marshal:updates");
});

test("focus holds on the row across a redraw, whatever the view changes", async () => {
  await show(
    viewOf({
      lines: ["Its installer did not start.", "Marshal checks again at 05:15."],
      updates: "The update to 0.4.1 did not install.",
    }),
  );
  assert.equal(selectedTab(), "settings");
  assert.equal(focusedKey(), "marshal:updates");
  assert.equal(document.activeElement, withKey("marshal:updates"));
  // the row that has focus is the one this view drew
  assert.match(
    text(withKey("marshal:updates")),
    /The update to 0\.4\.1 did not/,
  );
});

test("a redraw while the row has no focus does not take focus to it", async () => {
  withKey("tab:pools").focus();
  await show(viewOf({ lines: ["Its installer did not start."] }));
  assert.equal(focusedKey(), "tab:pools");
});

test("a target the view does not draw leaves focus where it was", async () => {
  await show(
    viewOf({ lines: ["Its installer did not start."], updates: null }),
  );
  assert.equal(withKey("marshal:updates"), undefined);
  link().focus();
  const before = document.activeElement;
  link().dispatchEvent({ type: "click" });
  await settle();
  assert.equal(document.activeElement, before);
  assert.equal(focusedKey(), link().getAttribute("data-key"));
});
