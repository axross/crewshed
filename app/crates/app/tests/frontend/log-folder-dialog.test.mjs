// the dialog that says Open Log Folder could not open the folder, run with
// `mise run test:app-frontend`: how a screen reader reads it, where focus is, what Tab and Esc
// do, that the page behind is inert only while it shows, what happens while another dialog is
// open, and that the stop confirmation keeps its two buttons; the page is loaded as it is,
// over a stand-in for the document and for the app's `invoke` and `listen`.

import assert from "node:assert/strict";
import test from "node:test";

import { installDocument } from "./document.mjs";
import { banner, listView, regionOf } from "./view.mjs";

const SENTENCE =
  "The log folder %LOCALAPPDATA%\\crewshed\\logs\\ does not exist.";
const LINK = "banner-link:restart_limit:log_folder";
const STOP = {
  title: "Stop all runners?",
  body: "Jobs that are running are cancelled.",
  confirm: "Stop All",
  cancel: "Cancel",
};

let revision = 0;

function shown() {
  revision += 1;
  return {
    revision,
    announce: [],
    view: listView({
      header: {
        heading: "Running",
        line: "Running since today 03:45",
        controls: [],
        tokens_chip: null,
        settings_chip: null,
        opens_on: "pools",
      },
      region: regionOf({
        items: [banner("restart_limit", { link: true })],
      }),
      poolsNote: null,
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
let refusal = SENTENCE;

globalThis.window = {
  __TAURI__: {
    core: {
      invoke: (command, args) => {
        calls.push({ command, args });
        if (command === "read_view") return Promise.resolve(shown());
        if (command === "open_log_folder" && refusal) {
          return Promise.reject(refusal);
        }
        return Promise.resolve(null);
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

const elements = (root) => [...root.descendants()];
const byKey = (key) =>
  elements(app).find((element) => element.getAttribute("data-key") === key);
const byId = (id) =>
  elements(layer).find((element) => element.getAttribute("id") === id);
const dialog = () =>
  elements(layer).find((element) => element.getAttribute("role"));
const buttons = () =>
  elements(layer).filter((element) => element.tag === "button");
/** the text an element shows, its descendants' included. */
const text = (element) =>
  elements(element)
    .map((node) => node.textContent)
    .join("");

function key(name, { shiftKey = false } = {}) {
  let prevented = false;
  (dialog() ?? app).dispatchEvent({
    type: "keydown",
    key: name,
    shiftKey,
    preventDefault: () => {
      prevented = true;
    },
  });
  return prevented;
}

function escape() {
  document.dispatchEvent({
    type: "keydown",
    key: "Escape",
    preventDefault() {},
  });
}

/** presses the link while the app's command rejects with `refusal`. */
async function fail() {
  byKey(LINK).focus();
  byKey(LINK).dispatchEvent({ type: "click" });
  await settle();
}

await settle();

test("the failure opens an alert dialog named by its heading and described by the app's sentence", async () => {
  await fail();
  const found = dialog();
  assert.equal(found.getAttribute("role"), "alertdialog");
  assert.equal(found.getAttribute("aria-modal"), "true");
  const name = byId(found.getAttribute("aria-labelledby"));
  assert.equal(name.tag, "h2");
  assert.equal(text(name), "Marshal could not open the log folder");
  assert.equal(text(byId(found.getAttribute("aria-describedby"))), SENTENCE);
  assert.deepEqual(buttons().map(text), ["OK"]);
  assert.equal(buttons()[0].getAttribute("class"), "dialog-button neutral");
  assert.equal(document.activeElement, buttons()[0], "OK holds focus");
});

test("nothing is written to the live region, and the header's notice line stays empty", () => {
  assert.doesNotMatch(text(live), /log folder/);
  assert.equal(
    elements(app).filter((element) => element.classList.contains("notice"))
      .length,
    0,
  );
});

test("the page behind is inert while the dialog shows", () => {
  assert.equal(app.inert, true);
});

test("Tab and Shift+Tab stay on OK", () => {
  for (const shiftKey of [false, true]) {
    assert.ok(key("Tab", { shiftKey }), "the key was not kept in the dialog");
    assert.equal(document.activeElement, buttons()[0]);
  }
});

test("Esc closes the dialog, frees the page and returns focus to the link that was pressed", () => {
  escape();
  assert.equal(layer.children.length, 0);
  assert.equal(app.inert, false);
  assert.equal(document.activeElement, byKey(LINK));
});

test("OK closes it the same way", async () => {
  await fail();
  assert.equal(app.inert, true);
  buttons()[0].dispatchEvent({ type: "click" });
  assert.equal(layer.children.length, 0);
  assert.equal(app.inert, false);
  assert.equal(document.activeElement, byKey(LINK));
});

test("the folder's other failure sentence is the body as it comes", async () => {
  refusal =
    "The log folder %LOCALAPPDATA%\\crewshed\\logs\\ did not open: Access is denied. (os error 5)";
  try {
    await fail();
    assert.equal(
      text(byId(dialog().getAttribute("aria-describedby"))),
      refusal,
    );
    escape();
  } finally {
    refusal = SENTENCE;
  }
});

test("a second failure that arrives while the alert shows is dropped, and leaves no notice after OK", async () => {
  const link = byKey(LINK);
  link.focus();
  link.dispatchEvent({ type: "click" });
  link.dispatchEvent({ type: "click" });
  await settle();
  assert.equal(layer.children.length, 1, "a second dialog opened");
  assert.doesNotMatch(text(live), /log folder/);
  const notices = () =>
    elements(app).filter((element) => element.classList.contains("notice"));
  assert.equal(notices().length, 0);
  buttons()[0].dispatchEvent({ type: "click" });
  assert.equal(layer.children.length, 0);
  assert.equal(notices().length, 0, "the second failure left a notice");
  assert.doesNotMatch(text(live), /log folder/);
});

function confirm() {
  handlers.get("marshal:confirm")({
    payload: { action: "stop_all", question: STOP },
  });
}

test("a Stop question from the menu closes the failure's alert and takes its place, with Cancel holding focus", async () => {
  await fail();
  assert.equal(
    text(byId(dialog().getAttribute("aria-labelledby"))),
    "Marshal could not open the log folder",
  );
  confirm();
  assert.equal(layer.children.length, 1, "the alert did not give way");
  assert.equal(
    text(byId(dialog().getAttribute("aria-labelledby"))),
    STOP.title,
  );
  assert.deepEqual(buttons().map(text), ["Cancel", "Stop All"]);
  assert.equal(
    document.activeElement,
    buttons()[0],
    "Cancel does not hold focus",
  );
  assert.equal(app.inert, true, "the page is not inert");
  assert.doesNotMatch(text(live), /log folder|does not exist/);
  assert.equal(
    elements(app).filter((element) => element.classList.contains("notice"))
      .length,
    0,
  );
  calls.length = 0;
  buttons()[0].dispatchEvent({ type: "click" });
  await settle();
  assert.equal(layer.children.length, 0);
  assert.equal(app.inert, false);
  assert.equal(
    document.activeElement,
    byKey(LINK),
    "focus did not return to the link",
  );
  assert.deepEqual(calls, [], "Cancel asked the app for something");
});

test("a Stop question that arrives while another Stop question is open is not drawn", () => {
  confirm();
  handlers.get("marshal:confirm")({
    payload: { action: "stop_all", question: { ...STOP, title: "Again?" } },
  });
  assert.equal(layer.children.length, 1);
  assert.equal(
    text(byId(dialog().getAttribute("aria-labelledby"))),
    STOP.title,
  );
  escape();
});

test("another dialog that is open stays, and the failure is drawn in the notice line and said", async () => {
  confirm();
  assert.equal(
    text(byId(dialog().getAttribute("aria-labelledby"))),
    STOP.title,
  );
  await fail();
  assert.equal(layer.children.length, 1, "a second dialog opened");
  assert.equal(
    text(byId(dialog().getAttribute("aria-labelledby"))),
    STOP.title,
  );
  assert.deepEqual(
    elements(app)
      .filter((element) => element.classList.contains("notice"))
      .map(text),
    [SENTENCE],
  );
  assert.match(text(live), /does not exist\./);
  escape();
  assert.equal(layer.children.length, 0);
});

test("the stop confirmation keeps its two buttons, Cancel first and holding focus, and Tab swaps them", () => {
  confirm();
  const [cancel, stop] = buttons();
  assert.deepEqual([cancel, stop].map(text), ["Cancel", "Stop All"]);
  assert.equal(document.activeElement, cancel);
  key("Tab");
  assert.equal(document.activeElement, stop);
  key("Tab", { shiftKey: true });
  assert.equal(document.activeElement, cancel);
  escape();
  assert.equal(layer.children.length, 0);
});

test("Stop All runs stop_all once and Cancel runs nothing, and focus returns to the opener either way", async () => {
  for (const [answer, runs] of [
    ["Stop All", 1],
    ["Cancel", 0],
  ]) {
    byKey(LINK).focus();
    calls.length = 0;
    confirm();
    buttons()
      .find((button) => text(button) === answer)
      .dispatchEvent({ type: "click" });
    await settle();
    assert.equal(
      calls.filter((call) => call.command === "stop_all").length,
      runs,
      `${answer}: stop_all calls`,
    );
    assert.equal(layer.children.length, 0);
    assert.equal(document.activeElement, byKey(LINK), `${answer}: focus`);
  }
});
