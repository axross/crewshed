// the setup list of a first run, run with `mise run test:app-frontend`: the state message whose
// steps are an ordered list, each with an aria-hidden mark, its hidden word, its name and its
// state, under the heading "Note: Set up Crewshed", with the action and the link under the list
// and no count beside the heading while the list is all the region holds.

import assert from "node:assert/strict";
import test from "node:test";

import { loadPage, text } from "./page.mjs";
import { listView, regionOf, setupList } from "./view.mjs";

const page = await loadPage(listView({}));

const STEPS = [
  ["done", "Configuration", "Read today 03:15"],
  ["next", "Runner image", "Building: 9 min 0 s so far."],
  ["later", "Tokens", "3 repositories have no token. Set them on Tokens."],
  ["later", "Start All", "Not started yet"],
];

function withClass(name) {
  return page.elements().filter((element) => element.classList.contains(name));
}

async function showList(list, count = null) {
  await page.show(listView({ region: regionOf({ count, state: list }) }));
  return withClass("banner")[0];
}

test("the heading starts with the hidden word Note and the steps are an ordered list", async () => {
  const box = await showList(setupList(STEPS));
  assert.equal(box.getAttribute("data-kind"), "set_up");
  const [, body] = box.children;
  const [label, list] = body.children;
  assert.equal(text(label), "Note: Set up Crewshed");
  assert.equal(label.children[0].textContent, "Note: ");
  assert.ok(label.children[0].classList.contains("vh"));
  assert.equal(list.tag, "ol");
  assert.deepEqual(
    list.children.map((step) => [step.tag, step.getAttribute("data-progress")]),
    STEPS.map(([progress]) => ["li", progress]),
  );
});

test("each step reads its hidden word, its name and its state, after a mark assistive technology skips", async () => {
  await showList(setupList(STEPS));
  const steps = withClass("step");
  assert.equal(steps.length, 4);
  for (const [at, [progress, name, state]] of STEPS.entries()) {
    const [mark, label, words] = steps[at].children;
    assert.equal(mark.getAttribute("aria-hidden"), "true");
    // a check once done, else the step's place in the order
    if (progress === "done") {
      assert.equal(mark.tag, "svg");
      assert.ok(mark.classList.contains("done"));
    } else {
      assert.equal(mark.textContent, String(at + 1));
      assert.ok(mark.classList.contains("number"));
    }
    const word = {
      done: "Done: ",
      next: "Next: ",
      later: "Later: ",
    }[progress];
    assert.equal(label.children[0].textContent, word);
    assert.ok(label.children[0].classList.contains("vh"));
    assert.equal(text(label), `${word}${name}`);
    assert.equal(words.textContent, state);
    assert.ok(words.classList.contains("wrap"), "a long path can break");
  }
});

test("the action and the link stand under the list and the line that follows it", async () => {
  const stop = {
    action: "Stop the Build",
    actionName: "stop_build",
    look: "destructive",
  };
  const box = await showList(
    setupList(STEPS, {
      ...stop,
      link: true,
      lines: ["Docker's output goes to the log in the log folder."],
    }),
  );
  const body = box.children[1];
  assert.deepEqual(
    body.children.map((child) => child.tag),
    ["p", "ol", "p", "div"],
  );
  const actions = body.children[3];
  assert.ok(actions.classList.contains("banner-actions"));
  assert.deepEqual(
    actions.children.map((child) => text(child)),
    ["Stop the Build", "Open Log Folder"],
  );
});

test("the region is drawn with no count while the list is all it holds", async () => {
  await showList(setupList(STEPS));
  const [region] = withClass("region");
  const [head] = region.children;
  assert.deepEqual(
    head.children.map((child) => child.tag),
    ["h2"],
  );
  assert.equal(head.children[0].textContent, "Messages");
  assert.equal(withClass("region-items").length, 0);
});

test("a step's words are set as text and never read as markup", async () => {
  const markup = "<img src=x onerror=alert(1)> and <b>bold</b>";
  await showList(
    setupList([
      ["next", "Configuration", `C:\\${markup} does not exist.`],
      ["later", "Start All", "Not started yet"],
    ]),
  );
  const [state] = withClass("step-state");
  assert.equal(state.textContent, `C:\\${markup} does not exist.`);
  assert.deepEqual(state.children, []);
});

test("a message that is not the list draws no steps", async () => {
  await showList({ ...setupList(STEPS), steps: undefined });
  assert.equal(withClass("steps").length, 0);
  assert.equal(page.elements().filter((e) => e.tag === "ol").length, 0);
});
