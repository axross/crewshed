// the jump of the listener items, run with `mise run test:app-frontend`: the view names a link's
// label and its target, and the page follows it. Show the token selects the Tokens tab and moves
// focus to that token's action, the focus holds when the window is drawn again, two pools that
// share a token keep a key each for their links, and a target the view does not draw leaves
// focus where it was; the page is loaded as it is, over a stand-in for the document and for the
// app's `invoke` and `listen`.

import assert from "node:assert/strict";
import test from "node:test";

import { Element, installDocument } from "./document.mjs";
import { banner, listView, regionOf } from "./view.mjs";

const OWNER = "owner/app";

function item(pool, target = `row:${OWNER}:primary`) {
  return {
    ...banner("not_listening", { tone: "warning" }),
    heading: `${pool} is not listening`,
    key: pool,
    lines: ["GitHub refused its token. Replace it on Tokens."],
    link: {
      label: "Show the token",
      opens: { jump: { tab: "tokens", target } },
    },
    announcement: "",
  };
}

function tokenRow(repository, label) {
  return {
    repository,
    pools: "Used by pools ci-large and ci-small",
    state: "rejected",
    state_text: "GitHub refused the token.",
    status: null,
    controls: [
      {
        action: { replace_token: repository },
        label,
        look: "tonal",
        available: true,
        reason: null,
        confirmation: null,
      },
    ],
    form: null,
    confirming_removal: false,
  };
}

/** the window with an item for each pool in `pools`, and a Tokens row when `row` says so. */
function viewOf({ pools = ["ci-large"], row = true, target } = {}) {
  return listView({
    region: regionOf({
      count: `${pools.length} warning`,
      items: pools.map((pool) => item(pool, target)),
    }),
    tokens: {
      intro: "Tokens.",
      rows: row ? [tokenRow(OWNER, "Replace Token")] : [],
    },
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
          command === "read_view" ? shown(viewOf()) : null,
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

function links() {
  return elements().filter(
    (element) => element.getAttribute("role") === "link",
  );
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

function focusedKey() {
  return document.activeElement?.getAttribute("data-key") ?? null;
}

const ACTION = `row:${OWNER}:primary`;

await settle();
reflectIds();

test("a click selects Tokens, moves focus to the token's action and asks the app for nothing", async () => {
  assert.equal(selectedTab(), "pools");
  calls.length = 0;
  links()[0].dispatchEvent({ type: "click" });
  await settle();
  assert.equal(selectedTab(), "tokens");
  assert.equal(document.activeElement, withKey(ACTION));
  assert.equal(text(withKey(ACTION)), "Replace Token");
  assert.deepEqual(calls, []);
});

test("focus holds on the action across a redraw, whatever the view changes", async () => {
  await show(viewOf({ pools: ["ci-large", "ci-small"] }));
  assert.equal(selectedTab(), "tokens");
  assert.equal(focusedKey(), ACTION);
  assert.equal(document.activeElement, withKey(ACTION));
});

test("an item's link has a key of its kind, its pool and its target", async () => {
  await show(viewOf({ pools: ["ci-large"] }));
  assert.deepEqual(
    links().map((link) => link.getAttribute("data-key")),
    ["banner-link:not_listening:ci-large:jump:row:owner/app:primary"],
  );
});

test("pools that share a token keep a key each for their links, and focus returns to the same one", async () => {
  await show(viewOf({ pools: ["ci-large", "ci-small"] }));
  const keys = links().map((link) => link.getAttribute("data-key"));
  assert.equal(new Set(keys).size, 2);
  links()[1].focus();
  const before = document.activeElement;
  // a third pool changes the view, so that the page draws it again with new elements
  await show(viewOf({ pools: ["ci-large", "ci-small", "ci-extra"] }));
  const after = links().map((link) => link.getAttribute("data-key"));
  assert.deepEqual(after.slice(0, 2), keys);
  assert.notEqual(document.activeElement, before);
  assert.equal(document.activeElement, links()[1]);
  assert.equal(focusedKey(), keys[1]);
});

test("focus stays on a pool's link while another pool that shares its token appears and goes", async () => {
  await show(viewOf({ pools: ["ci-large"] }));
  const key = links()[0].getAttribute("data-key");
  links()[0].focus();
  await show(viewOf({ pools: ["ci-large", "ci-small"] }));
  assert.equal(focusedKey(), key);
  await show(viewOf({ pools: ["ci-large"] }));
  assert.equal(focusedKey(), key);
  assert.equal(document.activeElement, links()[0]);
});

test("a target the view does not draw leaves focus where it was", async () => {
  await show(viewOf({ row: false }));
  assert.equal(withKey(ACTION), undefined);
  withKey("tab:pools").focus();
  elements()
    .find((element) => element.getAttribute("data-tab") === "pools")
    .dispatchEvent({ type: "click" });
  links()[0].focus();
  const before = document.activeElement;
  links()[0].dispatchEvent({ type: "click" });
  await settle();
  assert.equal(document.activeElement, before);
  assert.equal(focusedKey(), links()[0].getAttribute("data-key"));
});
