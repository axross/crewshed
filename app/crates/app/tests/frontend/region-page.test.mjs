// the messages region that leads the list, run with `mise run test:app-frontend`: a
// section named by its heading, which only assistive technology reads, holding the state
// message and then the items as a list in the view's order; nothing is drawn while it
// holds nothing, and the full window has none; the page is loaded as it is, over a
// stand-in for the document and for the app's `invoke` and `listen`.

import assert from "node:assert/strict";
import test from "node:test";

import { Element, installDocument } from "./document.mjs";
import { banner, fullView, listView, regionOf } from "./view.mjs";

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

const handlers = new Map();

globalThis.window = {
  __TAURI__: {
    core: {
      invoke: (command) =>
        Promise.resolve(command === "read_view" ? shown(listView({})) : null),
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

async function show(view) {
  handlers.get("marshal:view")({ payload: shown(view) });
  await settle();
}

function elements() {
  return [...app.descendants()];
}

function withClass(name) {
  return elements().filter((element) => element.classList.contains(name));
}

function text(element) {
  return [element.textContent]
    .concat(
      element.children.map((child) =>
        child instanceof Element ? text(child) : child.text,
      ),
    )
    .join("");
}

const STATE = banner("restart_limit", { link: false });
const ITEMS = ["container_left", "no_tokens", "after_moved"].map((kind) =>
  banner(kind, { link: false }),
);

await settle();

test("the region is a section named Messages by a heading that only assistive technology reads", async () => {
  await show(listView({ region: regionOf({ state: STATE, items: ITEMS }) }));
  const [region] = withClass("region");
  assert.equal(region.tag, "section");
  const [heading] = region.children;
  assert.equal(heading.tag, "h2");
  assert.ok(heading.classList.contains("vh"));
  assert.equal(heading.textContent, "Messages");
  assert.equal(
    region.getAttribute("aria-labelledby"),
    heading.getAttribute("id"),
  );
  assert.equal(withClass("region").length, 1);
});

test("the state message comes first, then the items as list items in the view's order", async () => {
  await show(listView({ region: regionOf({ state: STATE, items: ITEMS }) }));
  const [region] = withClass("region");
  const [, state, list] = region.children;
  assert.equal(state.getAttribute("data-kind"), "restart_limit");
  assert.equal(list.tag, "ul");
  assert.deepEqual(
    list.children.map((item) => item.tag),
    ["li", "li", "li"],
  );
  assert.deepEqual(
    list.children.map((item) =>
      item.firstElementChild.getAttribute("data-kind"),
    ),
    ["container_left", "no_tokens", "after_moved"],
  );
  assert.deepEqual(
    withClass("banner").map((box) => box.getAttribute("data-kind")),
    ["restart_limit", "container_left", "no_tokens", "after_moved"],
  );
  assert.ok(text(region).includes(ITEMS[0].heading));
});

test("the region leads the list: it is drawn before the tabs' panels", async () => {
  await show(listView({ region: regionOf({ items: [ITEMS[0]] }) }));
  const scroller = elements().find((element) => element.tag === "main");
  assert.ok(scroller.children[0].classList.contains("region"));
  assert.ok(scroller.children[1].classList.contains("panel"));
});

test("a state message alone, or items alone, draw only what they hold", async () => {
  await show(listView({ region: regionOf({ state: STATE }) }));
  assert.equal(withClass("banner").length, 1);
  assert.equal(withClass("region-items").length, 0);
  await show(listView({ region: regionOf({ items: [ITEMS[0]] }) }));
  assert.equal(withClass("banner").length, 1);
  assert.equal(withClass("region-items").length, 1);
});

test("a region holding nothing draws no element at all", async () => {
  await show(listView({ region: regionOf({ state: STATE, items: ITEMS }) }));
  await show(listView({}));
  assert.equal(withClass("region").length, 0);
  assert.equal(withClass("banner").length, 0);
  const scroller = elements().find((element) => element.tag === "main");
  assert.ok(scroller.children[0].classList.contains("panel"));
});

test("a full window draws no region", async () => {
  await show(
    fullView({
      heading: "Marshal cannot reach its agent",
      lines: ["The log says why."],
      action: null,
      link: null,
      announcement: "Marshal cannot reach its agent. The log says why.",
    }),
  );
  assert.equal(withClass("region").length, 0);
  assert.equal(withClass("banner").length, 0);
});
