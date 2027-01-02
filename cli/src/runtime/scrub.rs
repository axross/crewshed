//! the text of an error as it may reach a log: no secret, one line, short.

use super::log::Masks;

/// what stands in place of a text that may hold a secret that nothing can mask.
const LEFT_OUT: &str = "<output left out: a token could not be read for masking>";

tokio::task_local! {
    /// what [`scrub_error_text`] hides besides its argument, for a read whose callers
    /// cut a program's text before anything else could mask it.
    pub(crate) static HIDDEN: Hidden;
}

#[derive(Default)]
pub(crate) struct Hidden {
    pub(crate) secrets: Masks,
    /// a secret to hide is not in `secrets`, so no text is let through.
    pub(crate) incomplete: bool,
}

impl Hidden {
    fn apply(&self, text: &str) -> String {
        if self.incomplete && !text.trim().is_empty() {
            LEFT_OUT.to_string()
        } else {
            self.secrets.apply(text)
        }
    }
}

/// the most characters of an error that reach a log, before the ellipsis.
pub const MAX_ERROR_CHARS: usize = 500;

/// `text` with each occurrence of `secret` replaced by `<token>`; an empty secret
/// replaces nothing.
#[must_use]
pub fn replace_secret(text: &str, secret: &str) -> String {
    if secret.is_empty() {
        text.to_string()
    } else {
        text.replace(secret, "<token>")
    }
}

/// `text` cut to its first `chars` characters followed by `...`; a text with no more
/// characters than that is returned as it is.
#[must_use]
pub(crate) fn cut_chars(mut text: String, chars: usize) -> String {
    if let Some((end, _)) = text.char_indices().nth(chars) {
        text.truncate(end);
        text.push_str("...");
    }
    text
}

/// replaces `secret` with `<token>`, collapses whitespace, and cuts the text to
/// [`MAX_ERROR_CHARS`] characters followed by `...`, for a registration error.
#[must_use]
pub fn scrub_error_text(text: &str, secret: &str) -> String {
    let mut replaced = replace_secret(text, secret);
    if let Ok(shown) = HIDDEN.try_with(|hidden| hidden.apply(&replaced)) {
        replaced = shown;
    }
    let collapsed = replaced.split_whitespace().collect::<Vec<_>>().join(" ");
    cut_chars(collapsed, MAX_ERROR_CHARS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_the_token_and_collapses_whitespace() {
        assert_eq!(
            scrub_error_text(
                "  bad\tcredentials\r\n for ghp_abc  and ghp_abc ",
                "ghp_abc"
            ),
            "bad credentials for <token> and <token>"
        );
    }

    #[test]
    fn a_cut_counts_characters_and_keeps_a_text_of_exactly_that_many() {
        let exact = "é".repeat(4);
        assert_eq!(cut_chars(exact.clone(), 4), exact);
        assert_eq!(cut_chars(format!("{exact}é"), 4), format!("{exact}..."));
    }

    #[test]
    fn cuts_at_500_characters_and_adds_an_ellipsis() {
        let exact = "a".repeat(500);
        assert_eq!(scrub_error_text(&exact, "t"), exact);
        let longer = "a".repeat(501);
        assert_eq!(scrub_error_text(&longer, "t"), format!("{exact}..."));
        let multibyte = "é".repeat(600);
        assert_eq!(scrub_error_text(&multibyte, "t").chars().count(), 503);
    }

    #[test]
    fn the_token_is_replaced_before_the_cut_so_no_part_of_it_survives_the_cut() {
        let text = format!("{}ghp_abc", "x ".repeat(248));
        let scrubbed = scrub_error_text(&text, "ghp_abc");
        assert!(scrubbed.ends_with("<tok..."), "{scrubbed}");
        assert!(!scrubbed.contains("ghp"));
    }

    #[test]
    fn an_empty_secret_replaces_nothing() {
        assert_eq!(scrub_error_text("a b", ""), "a b");
    }
}
