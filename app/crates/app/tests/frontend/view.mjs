// the view the page tests hand the page, built in one place so a change to the view's shape
// edits this file and not each test. A test passes what it needs to differ; the rest is the
// default most tests share. Imported by the tests, never run as one.

/** the Settings tab's body when a test does not look at it. */
function settingsTab() {
  return {
    intro: "Settings.",
    unavailable: null,
    reason_in_intro: false,
    groups: [],
    marshal: { title: "Marshal", rows: [] },
    chip: null,
  };
}

/** the footer when a test does not look at it; `footer` overrides only the fields it names. */
function footerOf(footer, imageLines = []) {
  return {
    github: [],
    image_lines: imageLines,
    warnings: [],
    configuration: "config.toml",
    note: "",
    ...footer,
  };
}

/** the region that leads the list: the count, the state message, if any, then the items in order. */
export function regionOf({ count = null, state = null, items = [] } = {}) {
  return { heading: "Messages", count, state, items };
}

/**
 * the list window's view. `poolsNote: null` puts `pools_note` in the body as null; omitted,
 * the key is absent. `imageLines` is the footer's image lines under the helper's own name,
 * so that tests never name `image_lines`; a `footer.image_lines` override wins over it.
 */
export function listView({
  editor,
  header = {
    heading: "Marshal",
    line: "Running",
    controls: [],
    opens_on: "pools",
  },
  region = regionOf(),
  pools = [],
  poolsNote,
  tokens = { intro: "Tokens.", rows: [] },
  settings = settingsTab(),
  imageLines,
  footer = {},
}) {
  return {
    window: {
      ...(editor ? { editor } : {}),
      body: {
        kind: "list",
        header,
        region,
        pools,
        ...(poolsNote === undefined ? {} : { pools_note: poolsNote }),
        stale: false,
        tokens,
        settings,
      },
      footer: footerOf(footer, imageLines),
    },
  };
}

/** the full-window message's view, the window that has no header and no tabs. */
export function fullView({
  heading,
  lines,
  action,
  link,
  announcement,
  footer = {},
}) {
  return {
    window: {
      body: { kind: "full", heading, lines, action, link, announcement },
      footer: footerOf(footer),
    },
  };
}

const TONE_WORDS = {
  error: "Error: ",
  warning: "Warning: ",
  neutral: "Note: ",
};

/**
 * one of the region's messages, with the action and the Open Log Folder link it offers; the
 * action runs `actionName`, the Build Image command unless a test says another, in `look`.
 */
export function banner(
  kind,
  {
    action = null,
    actionName = "build_image",
    look = "solid",
    link,
    tone = "error",
  },
) {
  return {
    kind,
    tone,
    tone_word: TONE_WORDS[tone],
    heading: `Banner ${kind}`,
    lines: ["One line.", "The log in the log folder says why."],
    action: action
      ? {
          action: actionName,
          label: action,
          look,
          available: true,
          reason: null,
          confirmation: null,
        }
      : null,
    link: link ? { label: "Open Log Folder", opens: "log_folder" } : null,
    announcement: `Banner ${kind}. One line.`,
  };
}
