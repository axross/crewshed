//! the environment that Windows gives a new terminal, put together from what it saves
//! for the computer, the user and the session, so that no variable of the caller
//! reaches the core. and the command line that Windows takes a program's arguments in.

use std::collections::BTreeMap;

/// the variables, each under its name in capitals, since Windows does not tell the two
/// cases apart.
#[derive(Debug, Default)]
pub(super) struct Saved {
    variables: BTreeMap<String, (String, String)>,
}

impl Saved {
    /// takes the variables of one source, a later one replacing an earlier one.
    /// `PATH` is the exception: the user's is added after the computer's, as Windows
    /// does. `expandable` values may name variables that earlier sources gave, and
    /// plain ones of the same source, which Windows therefore sets first.
    pub(super) fn add(&mut self, variables: impl IntoIterator<Item = (String, String, bool)>) {
        let (expandable, plain): (Vec<_>, Vec<_>) = variables
            .into_iter()
            .partition(|(.., expandable)| *expandable);
        for (name, value, expandable) in plain.into_iter().chain(expandable) {
            let value = if expandable {
                self.expand(&value)
            } else {
                value
            };
            let key = name.to_uppercase();
            let value = match self.variables.get(&key) {
                Some((_, earlier)) if key == "PATH" => {
                    format!("{};{value}", earlier.trim_end_matches(';'))
                }
                _ => value,
            };
            self.variables.insert(key, (name, value));
        }
    }

    pub(super) fn get(&self, name: &str) -> Option<&str> {
        self.variables
            .get(&name.to_uppercase())
            .map(|(_, value)| value.as_str())
    }

    #[cfg_attr(
        not(windows),
        expect(dead_code, reason = "a process on Windows alone is given them")
    )]
    pub(super) fn into_variables(self) -> impl Iterator<Item = (String, String)> {
        self.variables.into_values()
    }

    /// `value` with each `%NAME%` that is known replaced. it is not expanded by the
    /// system's call, which would read the caller's variables.
    pub(super) fn expand(&self, value: &str) -> String {
        let mut expanded = String::new();
        let mut rest = value;
        while let Some((before, after)) = rest.split_once('%') {
            expanded.push_str(before);
            match after.split_once('%') {
                Some((name, tail)) => match self.get(name) {
                    Some(known) => {
                        expanded.push_str(known);
                        rest = tail;
                    }
                    // the second sign can begin a name of its own
                    None => {
                        expanded.push('%');
                        expanded.push_str(name);
                        rest = after.get(name.len()..).unwrap_or_default();
                    }
                },
                None => {
                    expanded.push('%');
                    rest = after;
                }
            }
        }
        expanded.push_str(rest);
        expanded
    }
}

/// `arguments` as one command line that the C runtime's rules split back into them.
pub(super) fn command_line(arguments: &[&str]) -> String {
    let mut line = String::new();
    for argument in arguments {
        if !line.is_empty() {
            line.push(' ');
        }
        quote(argument, &mut line);
    }
    line
}

fn quote(argument: &str, line: &mut String) {
    if !argument.is_empty() && !argument.contains([' ', '\t', '"']) {
        line.push_str(argument);
        return;
    }
    line.push('"');
    let mut backslashes = 0_usize;
    for character in argument.chars() {
        match character {
            '\\' => backslashes += 1,
            '"' => {
                // each backslash before a quote is doubled, and the quote is escaped
                line.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                line.push('"');
                backslashes = 0;
            }
            other => {
                line.extend(std::iter::repeat_n('\\', backslashes));
                line.push(other);
                backslashes = 0;
            }
        }
    }
    line.extend(std::iter::repeat_n('\\', backslashes * 2));
    line.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variables(of: &[(&str, &str, bool)]) -> Vec<(String, String, bool)> {
        of.iter()
            .map(|(name, value, expandable)| {
                ((*name).to_string(), (*value).to_string(), *expandable)
            })
            .collect()
    }

    #[test]
    fn later_sources_win_and_the_users_path_follows_the_computers() {
        let mut saved = Saved::default();
        saved.add(variables(&[("SystemRoot", r"C:\Windows", false)]));
        saved.add(variables(&[
            ("Path", r"%SystemRoot%\system32;", true),
            ("TEMP", r"%SystemRoot%\TEMP", true),
        ]));
        saved.add(variables(&[("USERPROFILE", r"C:\Users\a", false)]));
        saved.add(variables(&[
            ("PATH", r"%USERPROFILE%\bin", true),
            ("Temp", r"%USERPROFILE%\Temp", true),
            ("PLAIN", "%USERPROFILE%", false),
        ]));
        assert_eq!(
            saved.get("path"),
            Some(r"C:\Windows\system32;C:\Users\a\bin")
        );
        assert_eq!(saved.get("TEMP"), Some(r"C:\Users\a\Temp"));
        assert_eq!(saved.get("PLAIN"), Some("%USERPROFILE%"));
    }

    /// the registry lists a key's values in no order of their kinds.
    #[test]
    fn a_sources_plain_values_are_set_before_its_expandable_ones() {
        let mut saved = Saved::default();
        saved.add(variables(&[
            ("Path", r"%TOOLS%\bin", true),
            ("TOOLS", r"C:\tools", false),
        ]));
        assert_eq!(saved.get("PATH"), Some(r"C:\tools\bin"));
    }

    #[test]
    fn a_name_that_is_not_known_stays_as_it_is() {
        let mut saved = Saved::default();
        saved.add(variables(&[("A", "1", false)]));
        for (value, expected) in [
            ("%NONE%", "%NONE%"),
            ("100%", "100%"),
            ("%%", "%%"),
            ("%NONE%A%", "%NONE1"),
            ("x%A%y%A%", "x1y1"),
        ] {
            assert_eq!(saved.expand(value), expected, "{value}");
        }
    }

    #[test]
    fn a_command_line_is_split_back_into_its_arguments() {
        let arguments = [
            r"C:\Program Files\core.exe",
            "detach",
            r#"a"b"#,
            r"ends in a backslash\",
            r"c:\plain\",
            "",
        ];
        assert_eq!(
            command_line(&arguments),
            r#""C:\Program Files\core.exe" detach "a\"b" "ends in a backslash\\" c:\plain\ """#
        );
    }
}
