//! what a job of launchd is told, and what `launchctl print` says of the jobs of a
//! domain.

/// the seconds launchd gives a core to end before it kills it. its own five would cut
/// a stop of the runners short.
const EXIT_TIMEOUT_SECONDS: u32 = 30;

/// a property list of one job that runs `program` with `args` once, in `folder`, with
/// `path` as its `PATH`; `None` when a value cannot be written in XML.
pub(super) fn property_list(
    label: &str,
    program: &str,
    args: &[&str],
    path: &str,
    folder: &str,
) -> Option<String> {
    let mut arguments = format!("<string>{}</string>", escaped(program)?);
    for arg in args {
        arguments.push_str(&format!("<string>{}</string>", escaped(arg)?));
    }
    // interactive, since launchd otherwise limits a job's use of the CPU and the disk
    Some(format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
<key>Label</key><string>{label}</string>
<key>ProgramArguments</key><array>{arguments}</array>
<key>EnvironmentVariables</key><dict><key>PATH</key><string>{path}</string></dict>
<key>WorkingDirectory</key><string>{folder}</string>
<key>ProcessType</key><string>Interactive</string>
<key>ExitTimeOut</key><integer>{EXIT_TIMEOUT_SECONDS}</integer>
<key>RunAtLoad</key><true/>
</dict>
</plist>
"#,
        label = escaped(label)?,
        path = escaped(path)?,
        folder = escaped(folder)?,
    ))
}

/// `text` as the content of an XML element; `None` for a control character, which XML
/// does not take.
fn escaped(text: &str) -> Option<String> {
    if text.chars().any(char::is_control) {
        return None;
    }
    Some(
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;"),
    )
}

/// the labels that begin with `prefix` of the jobs for which `printed`, the output of
/// `launchctl print <domain>`, reports no process.
pub(super) fn idle_jobs(printed: &str, prefix: &str) -> Vec<String> {
    jobs(printed, prefix)
        .filter(|(pid, _)| *pid == "0")
        .map(|(_, label)| label.to_string())
        .collect()
}

/// the process and the label of each job in the list of services whose label begins
/// with `prefix`. a line of the list is a process, a last status and a label.
pub(super) fn jobs<'a>(
    printed: &'a str,
    prefix: &'a str,
) -> impl Iterator<Item = (&'a str, &'a str)> {
    printed
        .lines()
        .skip_while(|line| line.trim() != "services = {")
        .skip(1)
        .take_while(|line| line.trim() != "}")
        .filter_map(move |line| {
            let mut words = line.split_whitespace();
            let pid = words.next()?;
            let label = words.next_back()?;
            label.starts_with(prefix).then_some((pid, label))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// lines as macOS 27.2.1 prints them, of a job that runs, one that has ended, one
    /// of another program, and one of the same name outside the list.
    const PRINTED: &str = "gui/501 = {
\ttype = login
\tservices = {
\t\t   34476      - \tapp.axross.crewshed-core.run.b
\t\t       0      0 \tapp.axross.crewshed-core.run.a
\t\t       0     -9 \tapp.axross.crewshed-core.test-0.c
\t\t       0      - \tcom.apple.mediacontinuityd
\t}
\tdisabled services = {
\t\t0 0 app.axross.crewshed-core.run.d
\t}
}
";

    #[test]
    fn only_our_jobs_without_a_process_are_idle() {
        assert_eq!(
            idle_jobs(PRINTED, "app.axross.crewshed-core.run."),
            ["app.axross.crewshed-core.run.a"]
        );
        assert_eq!(
            idle_jobs(PRINTED, "app.axross.crewshed-core.test-0."),
            ["app.axross.crewshed-core.test-0.c"]
        );
    }

    #[test]
    fn a_property_list_escapes_its_values_and_refuses_what_xml_cannot_hold() {
        let list = property_list("a<b", "/c&d", &["--e>f"], "/bin", "/g").unwrap();
        for written in [
            "<string>a&lt;b</string>",
            "<string>/c&amp;d</string><string>--e&gt;f</string>",
            "<key>ProcessType</key><string>Interactive</string>",
            "<key>ExitTimeOut</key><integer>30</integer>",
            "<key>PATH</key><string>/bin</string>",
            "<key>WorkingDirectory</key><string>/g</string>",
        ] {
            assert!(list.contains(written), "{written}: {list}");
        }
        // nothing starts it again, and nothing keeps it after it ends
        assert!(!list.contains("KeepAlive"), "{list}");
        assert_eq!(property_list("a", "/b\u{1}", &[], "/bin", "/g"), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn launchds_own_reader_accepts_the_property_list() {
        let file = std::env::temp_dir().join(format!("cs-plist-{}", std::process::id()));
        let list = property_list("a&b", "/c d", &["<e>"], "/bin", "/f").unwrap();
        std::fs::write(&file, list).unwrap();
        let status = std::process::Command::new("/usr/bin/plutil")
            .arg("-lint")
            .arg(&file)
            .output()
            .unwrap();
        std::fs::remove_file(&file).unwrap();
        assert!(status.status.success(), "{status:?}");
    }
}
