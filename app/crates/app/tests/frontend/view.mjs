// the view the page tests hand the page, built in one place so a change to the view's shape
// edits this file and not each test. A test passes what it needs to differ; the rest is the
// default most tests share. Imported by the tests, never run as one.

/** the Settings tab's body when a test does not look at it. */
const SETTINGS = {
  intro: "Settings.",
  unavailable: null,
  reason_in_intro: false,
  groups: [],
  marshal: { title: "Marshal", rows: [] },
  chip: null,
};

/** the footer when a test does not look at it; `imageLines` is its image lines. */
function footerOf({ imageLines = [], ...footer }) {
  return {
    github: [],
    warnings: [],
    configuration: "config.toml",
    note: "",
    ...footer,
    image_lines: imageLines,
  };
}

/**
 * the list window's view. `editor` is left out of the window when it is undefined, and
 * `poolsNote` out of the body; `footer` replaces the footer's fields, but its image lines.
 */
export function listView({
  editor,
  header = {
    heading: "Marshal",
    line: "Running",
    controls: [],
    opens_on: "pools",
  },
  banners = [],
  pools = [],
  poolsNote,
  tokens = { intro: "Tokens.", rows: [] },
  settings = SETTINGS,
  imageLines,
  footer = {},
} = {}) {
  return {
    window: {
      ...(editor ? { editor } : {}),
      body: {
        kind: "list",
        header,
        banners,
        pools,
        ...(poolsNote === undefined ? {} : { pools_note: poolsNote }),
        stale: false,
        tokens,
        settings,
      },
      footer: footerOf({ ...footer, imageLines }),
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
  imageLines,
  footer = {},
}) {
  return {
    window: {
      body: { kind: "full", heading, lines, action, link, announcement },
      footer: footerOf({ ...footer, imageLines }),
    },
  };
}

/** a banner of the list's banners, with the action and the Open Log Folder link it offers. */
export function banner(kind, { action = null, link }) {
  return {
    kind,
    tone: "error",
    heading: `Banner ${kind}`,
    lines: ["One line.", "The log in the log folder says why."],
    action: action
      ? {
          action: "build_image",
          label: action,
          look: "solid",
          available: true,
          reason: null,
          confirmation: null,
        }
      : null,
    link: link ? { label: "Open Log Folder", opens: "log_folder" } : null,
    announcement: `Banner ${kind}. One line.`,
  };
}
