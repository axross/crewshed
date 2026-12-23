// the jump of the update items, run with `mise run test:app-frontend`: the view names a link's
// label and its target, and the page follows it. Show Updates selects the Settings tab and moves
// focus to the Updates row of the "Crewshed" group, the focus holds when the window is drawn again,
// it asks the app for nothing, and a target the view does not draw leaves focus where it was; the
// page is loaded as it is, over a stand-in for the document and for the app's `invoke` and
// `listen`.

import assert from "node:assert/strict";
import test from "node:test";

import { focusedKey, loadPage, text } from "./page.mjs";
import { banner, listView, regionOf } from "./view.mjs";

const JUMP = { jump: { tab: "settings", target: "crewshed:updates" } };

/** the item of a failed update, with the jump the view gives it. */
function item(lines) {
  return {
    ...banner("update_failed", { tone: "warning" }),
    heading: "The update to 0.4.1 did not install",
    lines,
    link: { label: "Show Updates", opens: JUMP },
  };
}

function crewshedRow(term, value, key = null) {
  return { term, value, path: false, note: null, after: [], button: null, key };
}

/** the Settings tab, whose "Crewshed" group has an Updates row when `updates` says its lines. */
function settings(updates) {
  return {
    intro: "Settings.",
    unavailable: null,
    reason_in_intro: false,
    groups: [],
    crewshed: {
      title: "Crewshed",
      rows: [
        crewshedRow("Version", "0.4.0"),
        ...(updates
          ? [crewshedRow("Updates", updates, "crewshed:updates")]
          : []),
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

const { settle, show, elements, withKey, selectedTab, calls } = await loadPage(
  viewOf({ lines: ["Its installer did not start."] }),
);

function link() {
  return elements().find((element) => element.getAttribute("role") === "link");
}

function visiblePanel() {
  return elements()
    .filter((element) => element.getAttribute("role") === "tabpanel")
    .filter((panel) => !panel.hidden)
    .map((panel) => panel.getAttribute("id"));
}

test("the item's link is drawn as the view gives it, with a key of its own", () => {
  assert.equal(link().textContent, "Show Updates");
  assert.equal(
    link().getAttribute("data-key"),
    "banner-link:update_failed:jump:crewshed:updates",
  );
  assert.equal(link().getAttribute("tabindex"), "0");
});

test("the Updates row is a focus target by the key the view gives it, and no other row is", () => {
  const row = withKey("crewshed:updates");
  assert.equal(row.getAttribute("tabindex"), "-1");
  assert.deepEqual(
    elements()
      .filter((element) => element.getAttribute("tabindex") === "-1")
      .map((element) => element.getAttribute("data-key"))
      .filter((key) => key?.startsWith("crewshed:")),
    ["crewshed:updates"],
  );
});

test("a click selects Settings, moves focus to the Updates row and asks the app for nothing", async () => {
  assert.equal(selectedTab(), "pools");
  calls.length = 0;
  link().dispatchEvent({ type: "click" });
  await settle();
  assert.equal(selectedTab(), "settings");
  assert.deepEqual(visiblePanel(), ["panel-settings"]);
  assert.equal(document.activeElement, withKey("crewshed:updates"));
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
  assert.equal(focusedKey(), "crewshed:updates");
});

test("focus holds on the row across a redraw, whatever the view changes", async () => {
  await show(
    viewOf({
      lines: [
        "Its installer did not start.",
        "Crewshed checks again at 05:15.",
      ],
      updates: "The update to 0.4.1 did not install.",
    }),
  );
  assert.equal(selectedTab(), "settings");
  assert.equal(focusedKey(), "crewshed:updates");
  assert.equal(document.activeElement, withKey("crewshed:updates"));
  // the row that has focus is the one this view drew
  assert.match(
    text(withKey("crewshed:updates")),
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
  assert.equal(withKey("crewshed:updates"), undefined);
  link().focus();
  const before = document.activeElement;
  link().dispatchEvent({ type: "click" });
  await settle();
  assert.equal(document.activeElement, before);
  assert.equal(focusedKey(), link().getAttribute("data-key"));
});
