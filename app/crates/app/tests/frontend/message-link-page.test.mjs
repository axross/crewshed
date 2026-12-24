// the Open Log Folder link of the full-window message and of the list's banners, run with
// `mise run test:app-frontend`: it draws beside the message's one action, or alone, a click
// and Enter each ask the app to open the log folder with no arguments, and a failure opens
// the dialog that says it, with focus going back to the link once OK closes it, and nothing
// in the live region or the header's notice line; the page is loaded as it is, over a
// stand-in for the document and for the app's `invoke` and `listen`.

import assert from "node:assert/strict";
import test from "node:test";

import { Element, installDocument } from "./document.mjs";
import { banner, fullView, listView, regionOf } from "./view.mjs";

const HEADING = "Crewshed cannot reach its agent";
const REFUSED =
  "The log folder %LOCALAPPDATA%\\crewshed\\logs\\ did not open: Access is denied. (os error 5)";

const NOT_STARTED = "The agent did not answer.";

let revision = 0;

/** the footer fields both views override. */
const FOOTER_TEXT = {
  configuration: "Configuration: config.json",
  note: "A note.",
};

function listShown(region = regionOf(), line = "Stopped since today 03:45") {
  revision += 1;
  return {
    revision,
    announce: [],
    view: listView({
      header: {
        heading: "Stopped",
        line,
        controls: [
          {
            action: "start_all",
            label: "Start All",
            look: "solid",
            available: true,
            reason: null,
            confirmation: null,
          },
        ],
        tokens_chip: null,
        settings_chip: null,
        opens_on: "pools",
      },
      region,
      poolsNote: null,
      footer: FOOTER_TEXT,
    }),
  };
}

/** a full-window view; `link` is the message's Open Log Folder link, or none. */
function shown({ link, action = true }) {
  revision += 1;
  return {
    revision,
    announce: [],
    view: fullView({
      heading: HEADING,
      lines: ["The log in the log folder says why."],
      action: action
        ? {
            action: "try_again",
            label: "Try Again",
            look: "solid",
            available: true,
            reason: null,
            confirmation: null,
          }
        : null,
      link: link ? { label: "Open Log Folder", opens: "log_folder" } : null,
      announcement: `${HEADING}. The log in the log folder says why.`,
      footer: FOOTER_TEXT,
    }),
  };
}

const { app, live, layer } = Object.fromEntries(
  [...installDocument(["app", "live", "layer"])].map(([id, element]) => [
    id,
    element,
  ]),
);

const calls = [];
const handlers = new Map();
let refuse = false;
let refuseStart = false;

globalThis.window = {
  __TAURI__: {
    core: {
      invoke: (command, args) => {
        calls.push({ command, args });
        if (command === "read_view") {
          return Promise.resolve(shown({ link: true }));
        }
        if (command === "open_log_folder" && refuse) {
          return Promise.reject(REFUSED);
        }
        return command === "start_all" && refuseStart
          ? Promise.reject(NOT_STARTED)
          : Promise.resolve(null);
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

function elements() {
  return [...app.descendants()];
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

/** the dialog's one button, once the dialog is open. */
function okButton() {
  return [...layer.descendants()].find((element) => element.tag === "button");
}

function links() {
  return elements().filter(
    (element) => element.getAttribute("role") === "link",
  );
}

function enter() {
  let prevented = false;
  links()[0].dispatchEvent({
    type: "keydown",
    key: "Enter",
    preventDefault: () => {
      prevented = true;
    },
  });
  return () => prevented;
}

await settle();

test("the link draws beside Try Again, as a link that takes Tab and is named by its text", () => {
  const [link] = links();
  assert.equal(links().length, 1);
  assert.equal(link.textContent, "Open Log Folder");
  assert.equal(link.getAttribute("tabindex"), "0");
  assert.equal(link.getAttribute("aria-label"), null);
  assert.equal(link.getAttribute("data-key"), "link:log_folder");
  const beside = elements().find((element) => element.children.includes(link));
  const names = beside.children.map((child) => text(child));
  assert.deepEqual(names, ["Try Again", "Open Log Folder"]);
});

test("a click on the link asks the app to open the log folder, with no arguments", async () => {
  calls.length = 0;
  links()[0].dispatchEvent({ type: "click" });
  await settle();
  assert.deepEqual(calls, [{ command: "open_log_folder", args: {} }]);
});

test("Enter on the link does the same, and another key asks nothing", async () => {
  calls.length = 0;
  const prevented = enter();
  await settle();
  assert.deepEqual(calls, [{ command: "open_log_folder", args: {} }]);
  assert.ok(prevented());
  calls.length = 0;
  links()[0].dispatchEvent({ type: "keydown", key: " ", preventDefault() {} });
  await settle();
  assert.deepEqual(calls, []);
});

test("a failure opens the dialog, says nothing else, and OK returns focus to the link", async () => {
  refuse = true;
  const [link] = links();
  link.focus();
  calls.length = 0;
  link.dispatchEvent({ type: "click" });
  await settle();
  assert.doesNotMatch(text(live), /log folder/, "the live region said it");
  assert.equal(text(app).includes("did not open"), false);
  assert.equal(elements().filter((el) => el.tag === "header").length, 0);
  assert.match(text(layer), /Marshal could not open the log folder/);
  assert.match(text(layer), /did not open: Access is denied\. \(os error 5\)/);
  assert.equal(document.activeElement, okButton());
  okButton().dispatchEvent({ type: "click" });
  assert.equal(layer.children.length, 0);
  assert.equal(links()[0], link, "the link is not drawn again");
  assert.equal(document.activeElement, link);
  refuse = false;
});

test("a full window without the link draws none", async () => {
  handlers.get("marshal:view")({ payload: shown({ link: false }) });
  await settle();
  assert.equal(links().length, 0);
  assert.match(text(app), /Try Again/);
  handlers.get("marshal:view")({
    payload: shown({ link: false, action: false }),
  });
  await settle();
  assert.equal(links().length, 0);
  assert.doesNotMatch(text(app), /Try Again/);
});

test("a link alone, with no action, still draws", async () => {
  handlers.get("marshal:view")({
    payload: shown({ link: true, action: false }),
  });
  await settle();
  assert.equal(links().length, 1);
  assert.equal(links()[0].textContent, "Open Log Folder");
});

function notices() {
  return elements().filter((element) => element.classList.contains("notice"));
}

test("a failure on the full window leaves no notice for the list that replaces it, and the dialog stays over it", async () => {
  handlers.get("marshal:view")({ payload: shown({ link: true }) });
  await settle();
  refuse = true;
  links()[0].dispatchEvent({ type: "click" });
  await settle();
  refuse = false;
  handlers.get("marshal:view")({ payload: listShown() });
  await settle();
  assert.equal(notices().length, 0);
  assert.doesNotMatch(text(app), /did not open/);
  assert.doesNotMatch(text(live), /log folder/);
  assert.match(text(layer), /did not open: Access is denied\. \(os error 5\)/);
  okButton().dispatchEvent({ type: "click" });
  assert.equal(
    document.activeElement.getAttribute("data-key"),
    "heading",
    "the link is gone, so focus goes where the page sends it",
  );
});

test("a failure in the list window is drawn in its header and said in the live region", async () => {
  refuseStart = true;
  const [start] = elements().filter(
    (element) => element.getAttribute("data-key") === "start_all",
  );
  start.dispatchEvent({ type: "click" });
  await settle();
  refuseStart = false;
  assert.deepEqual(notices().map(text), [NOT_STARTED]);
  assert.match(text(live), /The agent did not answer\./);
});

const BUILD_FAILED_LINK = "banner-link:build_failed:log_folder";
const RESTART_LIMIT_LINK = "banner-link:restart_limit:log_folder";

function link(key) {
  return links().find((element) => element.getAttribute("data-key") === key);
}

async function showRegion(region, line) {
  handlers.get("marshal:view")({ payload: listShown(region, line) });
  await settle();
}

// two messages, one with an action beside its link and one with the link alone: the kinds
// only name them, and the page draws any kind in either place
const WITH_BOTH = regionOf({
  state: banner("build_failed", { action: "Build Again", link: true }),
  items: [banner("restart_limit", { link: true })],
});

test("a banner's link draws beside its action, or alone, each under a key of its own", async () => {
  await showRegion(WITH_BOTH);
  assert.deepEqual(
    links().map((element) => element.getAttribute("data-key")),
    [BUILD_FAILED_LINK, RESTART_LIMIT_LINK],
  );
  for (const element of links()) {
    assert.equal(element.textContent, "Open Log Folder");
    assert.equal(element.getAttribute("tabindex"), "0");
    assert.equal(element.getAttribute("aria-label"), null);
  }
  const names = (key) =>
    elements()
      .find((element) => element.children.includes(link(key)))
      .children.map(text);
  assert.deepEqual(names(BUILD_FAILED_LINK), [
    "Build Again",
    "Open Log Folder",
  ]);
  assert.deepEqual(names(RESTART_LIMIT_LINK), ["Open Log Folder"]);
});

test("a click or Enter on a banner's link asks the app to open the log folder, with no arguments", async () => {
  for (const key of [BUILD_FAILED_LINK, RESTART_LIMIT_LINK]) {
    calls.length = 0;
    link(key).dispatchEvent({ type: "click" });
    await settle();
    assert.deepEqual(calls, [{ command: "open_log_folder", args: {} }]);
    calls.length = 0;
    link(key).dispatchEvent({
      type: "keydown",
      key: "Enter",
      preventDefault() {},
    });
    await settle();
    assert.deepEqual(calls, [{ command: "open_log_folder", args: {} }]);
  }
});

test("a failure on a banner's link opens the dialog, and OK returns focus to the pressed link", async () => {
  for (const key of [BUILD_FAILED_LINK, RESTART_LIMIT_LINK]) {
    await showRegion(WITH_BOTH);
    refuse = true;
    link(key).focus();
    link(key).dispatchEvent({ type: "click" });
    await settle();
    refuse = false;
    assert.deepEqual(notices().map(text), []);
    assert.doesNotMatch(text(live), /log folder/);
    assert.ok(text(layer).includes(REFUSED), "the dialog lacks the sentence");
    // a view that differs while the dialog shows draws the link again, as a new element
    const before = link(key);
    await showRegion(WITH_BOTH, "Stopped since today 03:46");
    assert.notEqual(link(key), before, "the link was not drawn again");
    okButton().dispatchEvent({ type: "click" });
    assert.equal(
      document.activeElement.getAttribute("data-key"),
      key,
      "focus returns to the pressed link after the redraw",
    );
    assert.equal(document.activeElement, link(key));
  }
});

test("a banner without the link draws none", async () => {
  await showRegion(
    regionOf({
      state: banner("build_failed", { action: "Build Again", link: false }),
      items: [banner("restart_limit", { link: false })],
    }),
  );
  assert.equal(links().length, 0);
  assert.match(text(app), /Build Again/);
});
