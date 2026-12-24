// the window's two dialogs, each a modal over the whole window with focus on its first
// button, Esc closing it, and focus going back to where it was: the question a stop asks
// before it runs, and the notice that Open Log Folder could not open the folder.

import { nextId } from "./controls.js";
import { h } from "./dom.js";
import { icon } from "./icons.js";
import { closeTip } from "./tooltip.js";

let open = null;

export function dialogOpen() {
  return open !== null;
}

/** whether the dialog that is open is an alert, so a second one would only repeat it. */
export function alertOpen() {
  return open?.alert === true;
}

/** closes the dialog as a no, as Esc does. */
export function cancelDialog() {
  open?.close(false);
}

/**
 * puts one dialog in the layer unless another is open, and says whether it did. Tab and
 * Shift+Tab move between the buttons `makeButtons` returns, which are given `close`; the
 * first one holds focus. `alert` marks the dialog that tells a failure. `returnFocus` runs
 * once the dialog has closed, then `closed`, if given, with the answer.
 */
function present({
  title,
  body,
  bodyClass,
  alert = false,
  makeButtons,
  returnFocus,
  closed,
}) {
  if (open) {
    return false;
  }
  closeTip();
  const app = document.getElementById("app");
  const titleId = nextId("dialog-title");
  const bodyId = nextId("dialog-body");

  const close = (accepted) => {
    open = null;
    scrim.remove();
    app.inert = false;
    returnFocus();
    closed?.(accepted);
  };

  const buttons = makeButtons(close);
  const scrim = h(
    "div",
    { class: "scrim" },
    h(
      "div",
      {
        class: "dialog",
        role: "alertdialog",
        "aria-modal": "true",
        "aria-labelledby": titleId,
        "aria-describedby": bodyId,
        on: {
          keydown: (event) => {
            if (event.key === "Tab") {
              // with two buttons, Tab and Shift+Tab swap them; with one, focus stays
              event.preventDefault();
              const at = buttons.indexOf(document.activeElement);
              buttons[(at + 1) % buttons.length].focus();
            }
          },
        },
      },
      h(
        "div",
        { class: "dialog-text" },
        h("h2", { id: titleId, class: "heading", text: title }),
        h("p", { id: bodyId, class: bodyClass, text: body }),
      ),
      h("div", { class: "dialog-actions" }, buttons),
    ),
  );
  document.getElementById("layer").append(scrim);
  app.inert = true;
  open = { close, alert };
  buttons[0].focus();
  return true;
}

/**
 * asks `question` ({title, body, confirm, cancel}); `confirmed` runs on a yes, and
 * `returnFocus` runs once the question has closed, whichever the answer.
 */
export function askConfirmation(
  question,
  { iconName, confirmed, returnFocus },
) {
  present({
    title: question.title,
    body: question.body,
    returnFocus,
    closed: (accepted) => {
      if (accepted) {
        confirmed();
      }
    },
    makeButtons: (close) => [
      h("button", {
        type: "button",
        class: "dialog-button neutral",
        text: question.cancel,
        on: { click: () => close(false) },
      }),
      h(
        "button",
        {
          type: "button",
          class: "dialog-button confirm",
          on: { click: () => close(true) },
        },
        icon(iconName, 20),
        h("span", { text: question.confirm }),
      ),
    ],
  });
}

/**
 * tells `message` ({title, body, dismiss}) with one button; the button and Esc close it, and
 * `returnFocus` runs once it has closed. It says whether the dialog opened: another dialog
 * that is open stays, and nothing is drawn for the message then.
 */
export function showAlert(message, { returnFocus }) {
  return present({
    title: message.title,
    body: message.body,
    bodyClass: "wrap",
    alert: true,
    returnFocus,
    makeButtons: (close) => [
      h("button", {
        type: "button",
        class: "dialog-button neutral",
        text: message.dismiss,
        on: { click: () => close(false) },
      }),
    ],
  });
}
