// the Reload config.toml button of the configuration's item, run with `mise run test:app-frontend`:
// it runs the editor's reload, not an agent command, with the question about unapplied changes,
// returns focus to itself, is held back for the reasons the footer's button is, and has an
// accessible name apart from the footer's; the page is loaded as it is, over a stand-in for the
// document and for the app's `invoke` and `listen`.

import assert from "node:assert/strict";
import test from "node:test";

import { Element, installDocument } from "./document.mjs";
import { banner, listView, regionOf } from "./view.mjs";

const DOC = {
  revision: "source",
  status: "valid",
  settings: { routing_label: "axpc" },
  problems: [],
  pools: [{ name: "a", repository: "owner/a", runners: 2 }],
};

const CHANGE = { effects: [], repositories_released: [], applies: true };

const field = (key) => ({ key, kind: "text", label: key, absent: "Not set" });

const ITEM_KEY = "banner:reload_configuration";

/** the configuration's item, with the Reload config.toml button only when `withButton`. */
function item(withButton) {
  return {
    ...banner("configuration_last_valid", { tone: "warning" }),
    heading: "Crewshed runs the configuration it read today 03:15",
    lines: [
      "config.toml is not valid (line 9). Fix the file, then choose Reload config.toml.",
    ],
    link: null,
    action: withButton
      ? {
          action: "reload_configuration",
          label: "Reload config.toml",
          look: "tonal",
          available: true,
          reason: null,
          confirmation: null,
        }
      : null,
  };
}

let revision = 0;

function shown(withButton = true, reason = null) {
  revision += 1;
  return {
    revision,
    announce: [],
    view: listView({
      editor: {
        stopped: false,
        ...(reason ? { reason } : {}),
        settings: [field("routing_label")],
        pool: [field("name"), field("repository"), field("runners")],
        volume: [],
      },
      region: regionOf({ count: "1 warning", items: [item(withButton)] }),
      pools: [
        {
          ...DOC.pools[0],
          line: "Running",
          github_notes: [],
          runners: [],
          diagnostics: null,
        },
      ],
    }),
  };
}

const elements = installDocument(["app", "live", "layer"]);
const app = elements.get("app");
const handlers = new Map();
const calls = [];
let hold = null;

globalThis.window = {
  __TAURI__: {
    core: {
      invoke: async (command, args) => {
        if (command === "read_view") return shown();
        calls.push({ command, ...args });
        if (command !== "configuration") return undefined;
        if (args.request.kind === "read") return { kind: "read", value: DOC };
        await hold?.(args.request);
        return { kind: "change", value: CHANGE };
      },
    },
    event: {
      listen: async (name, handler) => {
        handlers.set(name, handler);
        return () => {};
      },
    },
  },
};
await import("../../frontend/main.js");
const { RELOAD_FROM_FOOTER, RELOAD_FROM_ITEM } =
  await import("../../frontend/editor.js");

const settle = () => new Promise((resolve) => setImmediate(resolve));
const turns = async () => {
  for (let turn = 0; turn < 4; turn += 1) await settle();
};
const byKey = (key) =>
  [...app.descendants()].find((element) => element.dataset.key === key);
const press = async (key) => {
  byKey(key).dispatchEvent({ type: "click" });
  await turns();
};
const reasonOf = (key) => {
  const id = byKey(key).getAttribute("aria-describedby");
  return [...app.descendants()].find(
    (element) => element.getAttribute("id") === id,
  )?.textContent;
};
/** the text of an element and of everything in it. */
const textOf = (element) =>
  [element.textContent]
    .concat(
      element.children.map((child) =>
        child instanceof Element ? textOf(child) : child.text,
      ),
    )
    .join("");
const reloads = () =>
  calls.filter(
    (call) =>
      call.command === "configuration" && call.request.kind === "reload",
  );

/** types a new runner count into the first pool's card, which makes a draft. */
async function draft() {
  const edit = [...app.descendants()].find((element) =>
    element.dataset.key?.startsWith("edit-pool:"),
  );
  await press(edit.dataset.key);
  const input = byKey(`config-field:${edit.dataset.key.split(":")[1]}:runners`);
  input.value = "3";
  input.dispatchEvent({ type: "input", target: input });
  await turns();
}

/** shows the view again, as the agent's next snapshot does, and lets the page draw it. */
async function redraw(withButton = true, reason = null) {
  handlers.get("marshal:view")({ payload: shown(withButton, reason) });
  await turns();
}

const escape = async () => {
  document.dispatchEvent({
    type: "keydown",
    key: "Escape",
    preventDefault() {},
  });
  await turns();
};

/** leaves what the last test opened: a review, a question and a draft. */
async function reset() {
  await escape();
  for (const key of ["cancel-config", "discard-config"]) {
    if (byKey(key)) await press(key);
  }
  await escape();
  calls.length = 0;
}

await settle();

test("the button's label is the step's words, and its name says it is the warning's, not the footer's", async () => {
  const button = byKey(ITEM_KEY);
  assert.equal(textOf(button), "Reload config.toml");
  assert.equal(button.getAttribute("aria-label"), RELOAD_FROM_ITEM);
  assert.equal(
    RELOAD_FROM_ITEM,
    "Reload config.toml in the configuration warning",
  );
  assert.notEqual(RELOAD_FROM_ITEM, RELOAD_FROM_FOOTER);
  const footer = byKey("reload-config");
  assert.equal(textOf(footer), "Reload config.toml");
  assert.equal(footer.getAttribute("aria-label"), RELOAD_FROM_FOOTER);
  assert.equal(
    RELOAD_FROM_FOOTER,
    "Reload config.toml on the configuration line",
  );
});

test("the button takes the look the view gives it, which for an item is never solid", async () => {
  assert.equal(byKey(ITEM_KEY).getAttribute("class"), "button tonal");
});

test("an item without the button draws none, and the footer keeps its own", async () => {
  await redraw(false);
  assert.equal(byKey(ITEM_KEY), undefined);
  assert.ok(byKey("reload-config"));
  await redraw(true);
});

test("pressing it runs the editor's reload and opens its review, with no agent command", async () => {
  await reset();
  await press(ITEM_KEY);
  assert.equal(reloads().length, 1);
  assert.equal(reloads()[0].request.check, true);
  assert.ok(byKey("confirm-config"), "the check opened a review");
  assert.deepEqual(
    calls.map((call) => call.command),
    ["configuration", "configuration"],
    "the file is read, then the reload is checked",
  );
});

test("cancelling the review returns focus to the button that started it", async () => {
  await reset();
  await press(ITEM_KEY);
  await press("cancel-config");
  assert.equal(document.activeElement, byKey(ITEM_KEY));
});

test("with unapplied changes it asks first, and Keep Editing returns focus to it", async () => {
  await reset();
  await draft();
  calls.length = 0;
  await press(ITEM_KEY);
  assert.deepEqual(reloads(), [], "nothing is reloaded before the answer");
  assert.ok(byKey("reload-now"), "the question is asked");
  assert.equal(document.activeElement, byKey("keep-editing"));
  await press("keep-editing");
  assert.equal(byKey("reload-now"), undefined);
  assert.equal(document.activeElement, byKey(ITEM_KEY));
  assert.deepEqual(reloads(), []);
});

test("the question's Reload carries on, and the review it opens returns focus to the item", async () => {
  await reset();
  await press(ITEM_KEY);
  await press("cancel-config");
  calls.length = 0;
  await draft();
  await press(ITEM_KEY);
  await press("reload-now");
  assert.equal(reloads().length, 1);
  assert.ok(byKey("confirm-config"));
  await press("cancel-config");
  assert.equal(document.activeElement, byKey(ITEM_KEY));
});

test("the footer's button still returns focus to the footer", async () => {
  await reset();
  await draft();
  await press("reload-config");
  assert.equal(document.activeElement, byKey("keep-editing"));
  await press("keep-editing");
  assert.equal(document.activeElement, byKey("reload-config"));
});

test("while a review holds the editor, the item's button is unavailable for the footer's reason", async () => {
  await reset();
  await press(ITEM_KEY);
  assert.ok(byKey("confirm-config"));
  const review = "Finish or cancel the review first.";
  assert.equal(byKey(ITEM_KEY).getAttribute("aria-disabled"), "true");
  assert.equal(reasonOf(ITEM_KEY), review);
  assert.equal(reasonOf("reload-config"), review);
  // an unavailable button does nothing
  calls.length = 0;
  await press(ITEM_KEY);
  assert.deepEqual(calls, []);
});

test("while the agent gives the editor a reason, the item's button is unavailable for it, in the neutral look", async () => {
  await reset();
  const reason = "Unavailable while Crewshed starts the runners.";
  await redraw(true, reason);
  assert.equal(byKey(ITEM_KEY).getAttribute("aria-disabled"), "true");
  assert.equal(byKey(ITEM_KEY).getAttribute("class"), "button neutral");
  assert.equal(reasonOf(ITEM_KEY), reason);
  assert.equal(reasonOf("reload-config"), reason);
  calls.length = 0;
  await press(ITEM_KEY);
  assert.deepEqual(calls, []);
  await redraw();
  assert.equal(byKey(ITEM_KEY).getAttribute("aria-disabled"), null);
  assert.equal(byKey(ITEM_KEY).getAttribute("class"), "button tonal");
});

test("pressing it from another tab selects the Pools tab, where the reload's notice and review show", async () => {
  await reset();
  await press("tab:tokens");
  assert.equal(byKey("tab:tokens").getAttribute("aria-selected"), "true");
  await press(ITEM_KEY);
  assert.equal(byKey("tab:pools").getAttribute("aria-selected"), "true");
  assert.equal(byKey("tab:tokens").getAttribute("aria-selected"), "false");
  assert.ok(byKey("confirm-config"), "the check opened a review");
});

test("while the question about unapplied changes is open, neither Reload button starts another reload; the question's own does", async () => {
  for (const key of [ITEM_KEY, "reload-config"]) {
    await reset();
    await draft();
    calls.length = 0;
    await press(key);
    assert.ok(byKey("reload-now"), "the question is asked");
    for (const again of [ITEM_KEY, "reload-config"]) {
      assert.equal(byKey(again).getAttribute("aria-disabled"), "true");
      assert.equal(
        reasonOf(again),
        "Answer the question about your changes first.",
      );
      await press(again);
    }
    assert.ok(byKey("reload-now"), "the question is still open");
    assert.deepEqual(reloads(), [], "no reload ran, and the draft is kept");
    await press("reload-now");
    assert.equal(reloads().length, 1);
    assert.ok(byKey("confirm-config"));
    // its focus returns to the button that asked
    await press("cancel-config");
    assert.equal(document.activeElement, byKey(key));
  }
});
