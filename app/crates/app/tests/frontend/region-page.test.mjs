// the messages region that leads the list, run with `mise run test:app-frontend`: a
// section named by its visible heading, with the view's count beside it, holding the state
// message on its band and then the items as a list in the view's order, each heading
// starting with its tone's hidden word and each action or link under its lines; nothing
// is drawn while it holds nothing, and the full window has none; the page is loaded as it
// is, over a stand-in for the document and for the app's `invoke` and `listen`.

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
const { RELOAD_FROM_ITEM } = await import("../../frontend/editor.js");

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

test("the region is a section named Messages by its visible heading, which holds no count", async () => {
  await show(
    listView({
      region: regionOf({
        count: "1 error · 3 warnings",
        state: STATE,
        items: ITEMS,
      }),
    }),
  );
  const [region] = withClass("region");
  assert.equal(region.tag, "section");
  const [head] = region.children;
  assert.ok(head.classList.contains("region-head"));
  const [heading, count] = head.children;
  assert.equal(heading.tag, "h2");
  assert.ok(!heading.classList.contains("vh"));
  assert.equal(heading.textContent, "Messages");
  assert.equal(
    region.getAttribute("aria-labelledby"),
    heading.getAttribute("id"),
  );
  assert.equal(count.textContent, "1 error · 3 warnings");
  assert.ok(count.classList.contains("low"));
  assert.equal(withClass("region").length, 1);
});

test("the count is drawn only when the view gives one", async () => {
  await show(listView({ region: regionOf({ state: STATE }) }));
  assert.equal(withClass("region-head")[0].children.length, 1);
  await show(
    listView({ region: regionOf({ count: "1 error", state: STATE }) }),
  );
  assert.equal(withClass("region-head")[0].children.length, 2);
  assert.equal(withClass("region-head")[0].children[1].textContent, "1 error");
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

test("a message carries its tone for the band: an error, a warning or a note", async () => {
  const warning = banner("restart_limit", { link: false, tone: "warning" });
  const note = banner("after_moved", { link: false, tone: "neutral" });
  await show(
    listView({
      region: regionOf({ state: warning, items: [STATE, note] }),
    }),
  );
  assert.deepEqual(
    withClass("banner").map((box) => box.getAttribute("data-tone")),
    ["warning", "error", "neutral"],
  );
});

test("each heading starts with its tone's hidden word, the state message's included", async () => {
  const warning = banner("container_left", { link: false, tone: "warning" });
  const note = banner("after_moved", { link: false, tone: "neutral" });
  await show(
    listView({ region: regionOf({ state: STATE, items: [warning, note] }) }),
  );
  const labels = withClass("banner").map((box) => box.querySelector(".label"));
  assert.deepEqual(
    labels.map((label) => label.firstElementChild.textContent),
    ["Error: ", "Warning: ", "Note: "],
  );
  assert.ok(
    labels.every((label) => label.firstElementChild.classList.contains("vh")),
  );
  assert.deepEqual(
    labels.map((label) => text(label)),
    [
      `Error: ${STATE.heading}`,
      `Warning: ${warning.heading}`,
      `Note: ${note.heading}`,
    ],
  );
});

test("the page draws the tone word the view gives, not one of its own", async () => {
  const probe = {
    ...banner("restart_limit", { link: false }),
    tone_word: "Probe: ",
  };
  await show(listView({ region: regionOf({ state: probe, items: [probe] }) }));
  for (const box of withClass("banner"))
    assert.equal(
      box.querySelector(".label").firstElementChild.textContent,
      "Probe: ",
    );
});

test("an action or a link stands under the message's lines", async () => {
  const withBoth = banner("build_failed", {
    action: "Build Again",
    link: true,
  });
  await show(
    listView({ region: regionOf({ state: withBoth, items: [withBoth] }) }),
  );
  for (const box of withClass("banner")) {
    const body = box.children[1];
    const parts = body.children.map((child) =>
      child.classList.contains("label")
        ? "heading"
        : child.classList.contains("banner-actions")
          ? "actions"
          : "lines",
    );
    assert.deepEqual(parts, ["heading", "lines", "lines", "actions"]);
  }
});

test("a configuration item's button is one of the region's list items, under its lines and apart from the footer's", async () => {
  const reload = banner("configuration_last_valid", {
    action: "Reload config.toml",
    actionName: "reload_configuration",
    look: "tonal",
    link: false,
    tone: "warning",
  });
  await show(listView({ region: regionOf({ items: [reload] }) }));
  const [region] = withClass("region");
  const [item] = region.children[1].children;
  assert.equal(item.tag, "li");
  const body = item.firstElementChild.children[1];
  assert.deepEqual(
    body.children.map((child) =>
      child.classList.contains("label")
        ? "heading"
        : child.classList.contains("banner-actions")
          ? "actions"
          : "lines",
    ),
    ["heading", "lines", "lines", "actions"],
  );
  const button = elements().find(
    (element) =>
      element.getAttribute("data-key") === "banner:reload_configuration",
  );
  assert.equal(button.getAttribute("aria-label"), RELOAD_FROM_ITEM);
});

test("a note about GitHub status is a list item holding its heading alone, or its heading and one line, and no button", async () => {
  const note = (kind, heading, lines) => ({
    ...banner(kind, { link: false, tone: "neutral" }),
    heading,
    lines,
  });
  await show(
    listView({
      region: regionOf({
        items: [
          note(
            "github_unavailable_for_now",
            "GitHub status unavailable for now: the agent has no room for another subscription",
            ["Asking again every 60 s."],
          ),
          note(
            "github_oversize",
            "GitHub's state cannot be shown for 3 runners: the agent's report is too large",
            [],
          ),
        ],
      }),
    }),
  );
  const [region] = withClass("region");
  const [first, second] = region.children[1].children;
  assert.deepEqual(
    [first, second].map((item) => item.tag),
    ["li", "li"],
  );
  const parts = (item) =>
    item.firstElementChild.children[1].children.map((child) =>
      child.classList.contains("label") ? "heading" : "lines",
    );
  assert.deepEqual(parts(first), ["heading", "lines"]);
  assert.deepEqual(parts(second), ["heading"]);
  assert.equal(withClass("banner-actions").length, 0);
  assert.equal(
    text(second),
    "Note: GitHub's state cannot be shown for 3 runners: the agent's report is too large",
  );
});

test("the region leads the list: it is drawn before the tabs' panels", async () => {
  await show(listView({ region: regionOf({ items: [ITEMS[0]] }) }));
  const scroller = elements().find((element) => element.tag === "main");
  assert.ok(scroller.children[0].classList.contains("region"));
  assert.ok(scroller.children[1].classList.contains("panel"));
});

test("only an error state message keeps its lines but the last in a details box", async () => {
  await show(listView({ region: regionOf({ state: STATE, items: ITEMS }) }));
  const [state, ...items] = withClass("banner");
  assert.equal(state.querySelector(".details").children.length, 1);
  assert.deepEqual(
    items.map((item) => item.querySelector(".details")),
    [null, null, null],
  );
});

test("a warning or a note as the state message keeps every line out of a details box", async () => {
  for (const tone of ["warning", "neutral"]) {
    await show(
      listView({
        region: regionOf({
          state: banner("restart_limit", { link: false, tone }),
        }),
      }),
    );
    const [state] = withClass("banner");
    assert.equal(state.querySelector(".details"), null, tone);
    assert.ok(
      text(state).includes("One line.The log in the log folder says why."),
      tone,
    );
  }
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
      heading: "Crewshed cannot reach its agent",
      lines: ["The log says why."],
      action: null,
      link: null,
      announcement: "Crewshed cannot reach its agent. The log says why.",
    }),
  );
  assert.equal(withClass("region").length, 0);
  assert.equal(withClass("banner").length, 0);
});
