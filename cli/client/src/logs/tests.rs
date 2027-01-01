use std::fs;
use std::io;
use std::path::PathBuf;

use super::files::{Directory, LogError, is_log_name};
use crate::{attempt, connection};

const FIRST: &str = "crewshed-20261227235959999-1.log";
const LAST: &str = "crewshed-20261228000000000-1234567890.log";

struct Fixture {
    root: PathBuf,
    path: PathBuf,
    #[cfg(unix)]
    uid: u32,
}

impl Fixture {
    fn new() -> io::Result<Self> {
        let root = std::env::temp_dir().canonicalize()?.join(attempt::new_id());
        fs::create_dir(&root)?;
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Ok(Self {
            path: root.join("logs"),
            #[cfg(unix)]
            uid: root.metadata()?.uid(),
            root,
        })
    }

    fn logs(&self) -> Directory<'_> {
        Directory {
            path: &self.path,
            #[cfg(unix)]
            uid: self.uid,
        }
    }

    fn write(&self, name: &str, text: &str) -> io::Result<()> {
        fs::create_dir_all(&self.path)?;
        let path = self.path.join(name);
        fs::write(&path, text)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.path, fs::Permissions::from_mode(0o700))?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn only_core_timestamps_and_one_to_ten_ascii_pid_digits_are_selectors() -> io::Result<()> {
    assert!(is_log_name(FIRST));
    assert!(is_log_name(LAST));
    let fixture = Fixture::new()?;
    for name in [
        "crewshed-20261228000000000-.log",
        "crewshed-20261228000000000-12345678901.log",
        "crewshed-2026122800000000-123.log",
        "crewshed-202612280000000000-123.log",
        "crewshed-20261228000000000-１２.log",
        "crewshed-20261228000000000-1.log\n",
        "crewshed-20261228000000000-1/2.log",
        "crewshed-20261228000000000-1\\2.log",
        "../crewshed-20261228000000000-1.log",
        "app-20261228000000000-123.log",
    ] {
        assert!(matches!(
            fixture.logs().read(Some(name), None),
            Err(LogError::InvalidParameter)
        ));
    }
    Ok(())
}

#[test]
fn an_absent_folder_stays_absent_and_only_an_explicit_name_fails() -> io::Result<()> {
    let fixture = Fixture::new()?;
    assert_eq!(fixture.logs().list(), Ok(Vec::new()));
    assert!(matches!(fixture.logs().read(None, None), Ok(None)));
    assert!(matches!(
        fixture.logs().read(Some(FIRST), None),
        Err(LogError::UnknownLog)
    ));
    assert!(!fixture.path.try_exists()?);
    Ok(())
}

#[test]
fn a_named_file_wins_over_the_active_log_which_wins_over_the_newest() -> io::Result<()> {
    let fixture = Fixture::new()?;
    fixture.write(LAST, "second\n")?;
    fixture.write(FIRST, "first\n")?;
    fixture.write("app-20261228000000001-1.log", "app")?;
    fixture.write("crewshed-other.log", "other")?;
    fs::create_dir(fixture.path.join("crewshed-20261228000000002-1.log"))?;
    let logs = fixture.logs();
    assert_eq!(logs.list(), Ok(vec![LAST.to_owned(), FIRST.to_owned()]));
    for (requested, active, expected, text) in [
        (None, None, LAST, "second\n"),
        (None, Some(FIRST), FIRST, "first\n"),
        (Some(LAST), Some(FIRST), LAST, "second\n"),
    ] {
        let read = logs.read(requested, active).ok().flatten();
        assert_eq!(
            read.as_ref()
                .map(|log| (log.name.as_str(), log.text.as_str())),
            Some((expected, text))
        );
    }
    Ok(())
}

#[test]
fn an_unavailable_active_log_never_defaults_to_an_older_file() -> io::Result<()> {
    let fixture = Fixture::new()?;
    fixture.write(FIRST, "older")?;
    let logs = fixture.logs();
    assert!(matches!(
        logs.read(None, Some(LAST)),
        Err(LogError::Unreadable)
    ));
    fixture.write(LAST, "active")?;
    fs::hard_link(fixture.path.join(LAST), fixture.root.join("outside"))?;
    assert!(matches!(
        logs.read(None, Some(LAST)),
        Err(LogError::Unreadable)
    ));
    for (requested, active) in [(Some(FIRST), Some(LAST)), (None, None)] {
        let log = logs.read(requested, active).ok().flatten();
        assert!(log.is_some_and(|log| log.name == FIRST && log.text == "older"));
    }
    fs::remove_file(fixture.path.join(FIRST))?;
    assert!(matches!(logs.read(None, Some(LAST)), Ok(None)));
    Ok(())
}

#[test]
fn masked_text_and_line_breaks_survive_but_controls_and_token_shapes_do_not() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let token = format!("ghp_{}", "a".repeat(16));
    fixture.write(
        FIRST,
        &format!("日本語 <masked>\n\n{token}\x1b[31m\r\u{009b}\u{202e}!"),
    )?;
    let log = fixture.logs().read(None, None).ok().flatten();
    assert_eq!(
        log.as_ref().map(|log| log.text.as_str()),
        Some("日本語 <masked>\n\n<masked>�[31m���!")
    );
    Ok(())
}

#[test]
fn escaped_text_and_the_request_id_count_towards_the_last_byte() -> io::Result<()> {
    use crate::envelope::{Id, JsonRpc, Outcome, Response};
    use serde_json::json;

    let fixture = Fixture::new()?;
    fixture.write(FIRST, "a\n\"b\"\\\x1b")?;
    let Some(log) = fixture.logs().read(None, None).ok().flatten() else {
        return Err(io::Error::other("missing fixture log"));
    };
    let id = Id::Text("a\\b".into());
    let frame = Response {
        jsonrpc: JsonRpc::V2,
        id: Some(id.clone()),
        outcome: Outcome::Result(json!({"log":FIRST, "lines":log.text})),
    };
    let room = connection::MAX_MESSAGE_BYTES - serde_json::to_vec(&frame)?.len() - 1;
    let check = |extra| {
        super::check_size(
            Some(&id),
            json!({"log":FIRST,"lines":""}),
            log.encoded_content + extra,
        )
    };
    assert!(check(room).is_ok());
    assert!(check(room + 1).is_err());
    Ok(())
}

#[test]
fn an_oversized_file_fails_without_a_partial_result() -> io::Result<()> {
    let fixture = Fixture::new()?;
    fixture.write(FIRST, "")?;
    fs::OpenOptions::new()
        .write(true)
        .open(fixture.path.join(FIRST))?
        .set_len(connection::MAX_MESSAGE_BYTES as u64 + 1)?;
    assert!(matches!(
        fixture.logs().read(None, None),
        Err(LogError::TooLarge)
    ));
    Ok(())
}

#[test]
fn the_json_size_of_displayed_text_decides_whether_a_large_log_fits() -> io::Result<()> {
    let fixture = Fixture::new()?;
    let size = 9 * 1024 * 1024;
    fixture.write(FIRST, &"\\".repeat(size))?;
    assert!(matches!(
        fixture.logs().read(None, None),
        Err(LogError::TooLarge)
    ));
    let text = "a".repeat(size);
    fixture.write(FIRST, &text)?;
    let log = fixture.logs().read(None, None).ok().flatten();
    assert!(log.is_some_and(|log| log.text == text));
    Ok(())
}

#[test]
fn invalid_utf8_fails_without_substituting_the_active_log() -> io::Result<()> {
    let fixture = Fixture::new()?;
    fixture.write(FIRST, "active")?;
    fixture.write(LAST, "")?;
    fs::write(fixture.path.join(LAST), b"partial\xff")?;
    assert!(matches!(
        fixture.logs().read(Some(LAST), Some(FIRST)),
        Err(LogError::Unreadable)
    ));
    Ok(())
}

#[test]
fn a_hard_link_to_a_private_file_is_neither_listed_nor_read() -> io::Result<()> {
    let fixture = Fixture::new()?;
    fixture.write(FIRST, "private")?;
    fixture.write(LAST, "active")?;
    fs::hard_link(fixture.path.join(FIRST), fixture.root.join("outside"))?;
    assert_eq!(fixture.logs().list(), Ok(vec![LAST.to_owned()]));
    assert!(matches!(
        fixture.logs().read(Some(FIRST), Some(LAST)),
        Err(LogError::UnknownLog)
    ));
    Ok(())
}

#[cfg(unix)]
#[test]
fn a_symlink_above_the_log_directory_blocks_listing_and_reading() -> io::Result<()> {
    let fixture = Fixture::new()?;
    fixture.write(FIRST, "private")?;
    let alias = fixture.root.join("alias");
    std::os::unix::fs::symlink(&fixture.root, &alias)?;
    let logs = Directory {
        path: &alias.join("logs"),
        ..fixture.logs()
    };
    assert_eq!(logs.list(), Err(LogError::Unreadable));
    assert!(matches!(
        logs.read(Some(FIRST), None),
        Err(LogError::Unreadable)
    ));
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_locked_older_log_cannot_block_the_active_read() -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;

    let fixture = Fixture::new()?;
    fixture.write(FIRST, "older")?;
    fixture.write(LAST, "active")?;
    let _held = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(fixture.path.join(FIRST))?;
    let log = fixture.logs().read(None, Some(LAST)).ok().flatten();
    assert!(log.is_some_and(|log| log.name == LAST && log.text == "active"));
    let mut cursor = super::Cursor::default();
    assert!(
        matches!(cursor.poll(&fixture.path, &crate::params::LogParams::default(), Some(LAST), "s1"),
        Ok(Some(update)) if update.lines == "active")
    );
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_parent_cannot_be_replaced_with_a_junction_during_a_visit() -> io::Result<()> {
    let mut fixture = Fixture::new()?;
    let parent = fixture.root.join("parent");
    let moved = fixture.root.join("moved");
    fixture.path = parent.join("logs");
    fixture.write(FIRST, "private")?;
    fixture.logs().try_replacing_ancestor(&parent, &moved)?;
    fs::rename(parent, moved)
}

#[cfg(unix)]
#[test]
fn links_and_open_permissions_never_turn_into_readable_logs() -> io::Result<()> {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let fixture = Fixture::new()?;
    fixture.write(FIRST, "private")?;
    let first = fixture.path.join(FIRST);
    symlink(&first, fixture.path.join(LAST))?;
    let logs = fixture.logs();
    assert_eq!(logs.list(), Ok(vec![FIRST.to_owned()]));
    assert!(matches!(
        logs.read(Some(LAST), Some(FIRST)),
        Err(LogError::UnknownLog)
    ));
    fs::set_permissions(&first, fs::Permissions::from_mode(0o644))?;
    assert_eq!(logs.list(), Ok(Vec::new()));
    assert!(matches!(
        logs.read(Some(FIRST), None),
        Err(LogError::UnknownLog)
    ));
    fs::set_permissions(&fixture.path, fs::Permissions::from_mode(0o755))?;
    assert_eq!(logs.list(), Err(LogError::Unreadable));
    let moved = fixture.root.join("elsewhere");
    fs::rename(&fixture.path, &moved)?;
    fs::set_permissions(&moved, fs::Permissions::from_mode(0o700))?;
    symlink(moved, &fixture.path)?;
    assert_eq!(logs.list(), Err(LogError::Unreadable));
    Ok(())
}

#[test]
fn a_follower_waits_then_drains_each_retained_log_once() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    let mut cursor = Cursor::default();
    let mut next = || {
        cursor
            .poll(&fixture.path, &LogParams::default(), None, "local")
            .map_err(|_| io::Error::other("poll failed"))
    };
    assert!(
        next()?.is_some_and(|update| update.log.is_none()
            && update.lines.is_empty()
            && update.replace)
    );
    assert!(next()?.is_none());
    fixture.write(FIRST, "first\n")?;
    assert!(next()?.is_some_and(|update| update.lines == "first\n" && update.replace));
    fixture.write(FIRST, "first\nlast\n")?;
    fixture.write("crewshed-20261228000000000-1.log", "middle\n")?;
    fixture.write(LAST, "new\n")?;
    for (expected, replace) in [("last\n", false), ("middle\n", true), ("new\n", true)] {
        assert!(
            next()?.is_some_and(|update| update.lines == expected && update.replace == replace)
        );
    }
    assert!(next()?.is_none());
    fs::remove_file(fixture.path.join(LAST))?;
    assert!(next()?.is_none());
    Ok(())
}

#[test]
fn partial_writes_cannot_expose_a_token_or_break_a_utf8_character() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;
    use std::io::Write;

    let fixture = Fixture::new()?;
    fixture.write(FIRST, "first\n")?;
    let mut file = fs::OpenOptions::new()
        .append(true)
        .open(fixture.path.join(FIRST))?;
    let mut cursor = Cursor::default();
    let mut next = || {
        cursor
            .poll(&fixture.path, &LogParams::default(), Some(FIRST), "s1")
            .map_err(|_| io::Error::other("poll failed"))
    };
    assert!(next()?.is_some());
    let mut printed = String::new();
    for part in [
        &b"label_gh"[..],
        b"p_planted",
        b"plantedplanted",
        b"planted\n\xe6",
        b"\x97\xa5\n",
    ] {
        file.write_all(part)?;
        if let Some(update) = next()? {
            printed.push_str(&update.lines);
        }
    }
    assert_eq!(printed, "label_gh<masked>\n日\n");
    assert!(next()?.is_none());
    Ok(())
}

#[test]
fn a_named_follower_checks_the_opened_file_again_after_each_update() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    fixture.write(FIRST, "old\n")?;
    fixture.write(LAST, "new\n")?;
    let mut cursor = Cursor::default();
    let params = LogParams {
        log: Some(FIRST.into()),
    };
    let mut next = || cursor.poll(&fixture.path, &params, Some(LAST), "s1");
    assert!(matches!(next(), Ok(Some(update)) if update.lines == "old\n"));
    assert!(matches!(next(), Ok(None)));
    fs::hard_link(fixture.path.join(FIRST), fixture.root.join("outside"))?;
    assert!(
        matches!(next(), Err(error) if error.data.reason == crate::error::ReasonCode::UnknownLog.into())
    );
    fs::remove_file(fixture.path.join(FIRST))?;
    fixture.write(FIRST, "replacement\n")?;
    assert!(
        matches!(next(), Err(error) if error.data.reason == crate::error::ReasonCode::UnknownLog.into())
    );
    Ok(())
}

#[test]
fn a_named_handoff_rejects_the_replacement_in_both_directions() -> io::Result<()> {
    use super::{Cursor, NamedLog};
    use crate::error::ReasonCode;
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    fixture.write(FIRST, "original\n")?;
    let pin = || {
        NamedLog::open(&fixture.path, FIRST)
            .map_err(|_| io::Error::other("could not pin the named file"))
    };
    let original = pin()?;
    assert!(original.check(&pin()?).is_ok());
    fs::rename(fixture.path.join(FIRST), fixture.root.join("old"))?;
    fixture.write(FIRST, "replacement\n")?;
    assert!(
        matches!(original.check(&pin()?), Err(error) if error.data.reason == ReasonCode::UnknownLog.into())
    );
    let params = LogParams {
        log: Some(FIRST.into()),
    };
    let mut local = Cursor::default();
    local
        .resume(Some(&original))
        .map_err(|_| io::Error::other("could not resume"))?;
    assert!(
        matches!(local.poll(&fixture.path, &params, None, "local"), Err(error) if error.data.reason == ReasonCode::UnknownLog.into())
    );
    Ok(())
}

#[test]
fn files_created_after_an_empty_scan_wait_for_the_next_poll() -> io::Result<()> {
    use super::{Cursor, follow::Source};
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    let mut cursor = Cursor::default();
    let poll =
        |cursor: &mut Cursor| cursor.poll(&fixture.path, &LogParams::default(), None, "local");
    assert!(matches!(poll(&mut cursor), Ok(Some(update)) if update.log.is_none()));
    let folder = fixture.logs();
    let listing = folder
        .names(|_| false)
        .map_err(|_| io::Error::other("scan failed"))?;
    fixture.write(FIRST, "A\n")?;
    fixture.write(LAST, "B\n")?;
    assert!(matches!(
        cursor.after_listing(&folder, &listing, Source::Local),
        Ok(None)
    ));
    assert!(matches!(poll(&mut cursor), Ok(Some(update)) if update.lines == "A\n"));
    assert!(matches!(poll(&mut cursor), Ok(Some(update)) if update.lines == "B\n"));
    fixture.write(LAST, "B\ntail\n")?;
    assert!(matches!(poll(&mut cursor), Ok(Some(update)) if update.lines == "tail\n"));
    assert!(matches!(poll(&mut cursor), Ok(None)));
    Ok(())
}

#[test]
fn each_unnamed_reader_skips_candidates_pruned_after_discovery() -> io::Result<()> {
    use super::{Cursor, follow::Source};
    use crate::params::LogParams;

    let gone = "crewshed-20261228000000000-1.log";
    let retained = "crewshed-20261228000000001-1.log";
    let active = "crewshed-20261228000000002-1.log";
    for source in [
        Source::Local,
        Source::Service(active),
        Source::BeforeSnapshot(active),
    ] {
        let fixture = Fixture::new()?;
        fixture.write(FIRST, "previous\n")?;
        let mut cursor = Cursor::default();
        let live = matches!(source, Source::Service(_)).then_some(FIRST);
        assert!(matches!(
            cursor.poll(&fixture.path, &LogParams::default(), live, "s1"),
            Ok(Some(_))
        ));
        fixture.write(gone, "pruned\n")?;
        fixture.write(retained, "retained\n")?;
        fixture.write(active, "active\n")?;
        let folder = fixture.logs();
        let listing = folder
            .names(|_| false)
            .map_err(|_| io::Error::other("scan failed"))?;
        fs::remove_file(fixture.path.join(gone))?;
        assert!(
            matches!(cursor.after_listing(&folder, &listing, source), Ok(Some(log)) if log.name == retained)
        );
        fs::remove_file(fixture.path.join(retained))?;
        let result = cursor.after_listing(&folder, &listing, source);
        match source {
            Source::BeforeSnapshot(_) => assert!(matches!(result, Ok(None))),
            _ => assert!(matches!(result, Ok(Some(log)) if log.name == active)),
        }
    }
    Ok(())
}

#[test]
fn a_vanished_candidate_cannot_finalize_a_partial_character() -> io::Result<()> {
    use super::{Cursor, follow::Source};
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    let mut cursor = Cursor::default();
    let params = LogParams::default();
    fixture.write(FIRST, "A\n")?;
    assert!(matches!(
        cursor.poll(&fixture.path, &params, None, "local"),
        Ok(Some(_))
    ));
    fs::write(fixture.path.join(FIRST), b"A\n\xe6")?;
    fixture.write(LAST, "B\n")?;
    let folder = fixture.logs();
    let listing = folder
        .names(|_| false)
        .map_err(|_| io::Error::other("scan failed"))?;
    fs::remove_file(fixture.path.join(LAST))?;
    assert!(
        matches!(cursor.after_listing(&folder, &listing, Source::Local),
        Ok(Some(log)) if log.position.incomplete && log.text.is_empty())
    );
    fixture.write(FIRST, "A\n日\n")?;
    assert!(matches!(cursor.poll(&fixture.path, &params, None, "local"),
        Ok(Some(update)) if update.lines == "日\n"));
    Ok(())
}

#[test]
fn a_reconnect_never_reads_the_snapshot_and_its_append_as_one_event() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;
    use std::io::Write;

    let fixture = Fixture::new()?;
    fixture.write(FIRST, "old\n")?;
    let mut local = Cursor::default();
    let params = LogParams::default();
    assert!(matches!(
        local.poll(&fixture.path, &params, None, "local"),
        Ok(Some(_))
    ));
    let chunk = "\\".repeat(9 * 1024 * 1024 / 2);
    fixture.write(LAST, &chunk)?;
    let mut service = Cursor::default();
    assert!(
        matches!(service.poll(&fixture.path, &params, Some(LAST), "s1"),
        Ok(Some(update)) if update.replace && update.lines == chunk)
    );
    fs::OpenOptions::new()
        .append(true)
        .open(fixture.path.join(LAST))?
        .write_all(chunk.as_bytes())?;
    assert!(matches!(
        fixture.logs().read(Some(LAST), None),
        Err(LogError::TooLarge)
    ));
    assert!(matches!(
        local.before_snapshot(&fixture.path, LAST),
        Ok(None)
    ));
    assert!(
        matches!(service.poll(&fixture.path, &params, Some(LAST), "s1"),
        Ok(Some(update)) if !update.replace && update.lines == chunk)
    );
    Ok(())
}

#[test]
fn a_reconnect_after_an_empty_poll_drains_before_the_active_snapshot() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    let mut cursor = Cursor::default();
    assert!(
        matches!(cursor.poll(&fixture.path, &LogParams::default(), None, "local"), Ok(Some(update)) if update.log.is_none())
    );
    fixture.write(FIRST, "first\n")?;
    fixture.write(LAST, "second\n")?;
    let mut cursor = cursor
        .reconnect(&fixture.path)
        .map_err(|_| io::Error::other("scan failed"))?;
    assert!(
        matches!(cursor.before_snapshot(&fixture.path, LAST), Ok(Some(update)) if update.lines == "first\n")
    );
    assert!(matches!(
        cursor.before_snapshot(&fixture.path, LAST),
        Ok(None)
    ));
    Ok(())
}

#[test]
fn a_reconnect_orders_distinct_processes_by_capture_even_after_clock_rollback() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;

    for prior in [true, false] {
        let fixture = Fixture::new()?;
        let params = LogParams::default();
        let local = |cursor: &mut Cursor| cursor.poll(&fixture.path, &params, None, "local");
        let mut cursor = Cursor::default();
        assert!(matches!(local(&mut cursor), Ok(Some(update)) if update.log.is_none()));
        if prior {
            fixture.write(LAST, "other run\n")?;
        }
        fixture.write(FIRST, "snapshot\n")?;
        let mut cursor = cursor
            .reconnect(&fixture.path)
            .map_err(|_| io::Error::other("scan failed"))?;
        let mut service = Cursor::default();
        let Ok(Some(snapshot)) = service.poll(&fixture.path, &params, Some(FIRST), "s1") else {
            return Err(io::Error::other("missing snapshot"));
        };
        if prior {
            assert!(matches!(cursor.before_snapshot(&fixture.path, FIRST),
                Ok(Some(update)) if update.lines == "other run\n"));
        } else {
            fixture.write(LAST, "other run\n")?;
        }
        assert!(matches!(
            cursor.before_snapshot(&fixture.path, FIRST),
            Ok(None)
        ));
        assert_eq!(snapshot.lines, "snapshot\n");
        assert!(cursor.snapshot(&fixture.path, snapshot.log).is_ok());
        assert!(cursor.resume(None).is_ok());
        // The display drops the common prefix on local takeover.
        assert!(matches!(local(&mut cursor), Ok(Some(update)) if update.lines == "snapshot\n"));
        if !prior {
            assert!(
                matches!(local(&mut cursor), Ok(Some(update)) if update.lines == "other run\n")
            );
        }
        assert!(matches!(local(&mut cursor), Ok(None)));
        let (current, text) = if prior {
            (FIRST, "snapshot\nappend\n")
        } else {
            (LAST, "other run\nappend\n")
        };
        fixture.write(current, text)?;
        assert!(matches!(local(&mut cursor), Ok(Some(update)) if update.lines == "append\n"));
        assert!(matches!(local(&mut cursor), Ok(None)));
    }
    Ok(())
}

#[test]
fn rotating_away_from_an_incomplete_character_fails_the_follow() -> io::Result<()> {
    use super::Cursor;
    use crate::error::ReasonCode;
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    fixture.write(FIRST, "old\n")?;
    let mut cursor = Cursor::default();
    let mut next = |active| cursor.poll(&fixture.path, &LogParams::default(), active, "s1");
    assert!(matches!(next(Some(FIRST)), Ok(Some(_))));
    fs::write(fixture.path.join(FIRST), b"old\n\xe3")?;
    assert!(matches!(next(Some(FIRST)), Ok(None)));
    fixture.write(LAST, "new\n")?;
    assert!(
        matches!(next(Some(LAST)), Err(error) if error.data.reason == ReasonCode::OperationFailed.into())
    );
    Ok(())
}

#[test]
fn short_token_words_are_masked_only_in_log_text() {
    assert!(matches!(super::display("ghp_label\n"), Ok(text) if text == "<masked>\n"));
    assert!(
        matches!(super::display_path("/ghp_label/logs"), Ok(path) if path == "/ghp_label/logs")
    );
}

#[test]
fn a_clock_rollback_keeps_the_new_log_across_a_restart_and_another_stop() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    let older = "crewshed-20261228000000000-1.log";
    fixture.write(older, "already retained\n")?;
    fixture.write(LAST, "B\n")?;
    let mut cursor = Cursor::default();
    let poll =
        |cursor: &mut Cursor| cursor.poll(&fixture.path, &LogParams::default(), None, "local");
    assert!(matches!(poll(&mut cursor), Ok(Some(update)) if update.lines == "B\n"));
    assert!(matches!(poll(&mut cursor), Ok(None)));
    fixture.write(LAST, "B\ntail\n")?;
    fixture.write(FIRST, "A\n")?;
    assert!(matches!(poll(&mut cursor), Ok(Some(update)) if update.lines == "tail\n"));
    assert!(matches!(poll(&mut cursor), Ok(Some(update)) if update.lines == "A\n"));
    assert!(matches!(
        cursor.before_snapshot(&fixture.path, FIRST),
        Ok(None)
    ));
    assert!(cursor.snapshot(&fixture.path, Some(FIRST.into())).is_ok());
    assert!(cursor.resume(None).is_ok());
    // The display drops this common prefix when it takes over locally.
    assert!(matches!(poll(&mut cursor), Ok(Some(update)) if update.lines == "A\n"));
    assert!(matches!(poll(&mut cursor), Ok(None)));
    fixture.write(FIRST, "A\nappend\n")?;
    assert!(matches!(poll(&mut cursor), Ok(Some(update)) if update.lines == "append\n"));
    fs::remove_file(fixture.path.join(older))?;
    assert!(matches!(poll(&mut cursor), Ok(None)));
    fixture.write(older, "new file\n")?;
    assert!(matches!(poll(&mut cursor), Ok(Some(update)) if update.lines == "new file\n"));
    Ok(())
}

#[test]
fn reconnecting_to_an_earlier_name_drains_the_previous_tail() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    fixture.write(LAST, "B\n")?;
    let mut cursor = Cursor::default();
    assert!(matches!(
        cursor.poll(&fixture.path, &LogParams::default(), None, "local"),
        Ok(Some(_))
    ));
    fixture.write(LAST, "B\ntail\n")?;
    fixture.write(
        "crewshed-20261228000000001-1234567890.log",
        "before rollback\n",
    )?;
    fixture.write(FIRST, "A\n")?;
    assert!(
        matches!(cursor.before_snapshot(&fixture.path, FIRST), Ok(Some(update)) if update.lines == "tail\n")
    );
    assert!(
        matches!(cursor.before_snapshot(&fixture.path, FIRST), Ok(Some(update)) if update.lines == "before rollback\n")
    );
    assert!(matches!(
        cursor.before_snapshot(&fixture.path, FIRST),
        Ok(None)
    ));
    Ok(())
}

#[test]
fn rotations_straddling_the_previous_cores_timestamp_stay_in_process_order() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;

    let previous = "crewshed-20261228000000000-42.log";
    let second = "crewshed-20261228000000001-1.log";
    let third = "crewshed-20261228000000002-1.log";
    for extra_rotation in [false, true] {
        for captured in [None, Some(FIRST), Some(second), Some(third)] {
            let fixture = Fixture::new()?;
            fixture.write(previous, "old\n")?;
            let mut cursor = Cursor::default();
            let local = |cursor: &mut Cursor| {
                cursor.poll(&fixture.path, &LogParams::default(), None, "local")
            };
            assert!(matches!(local(&mut cursor), Ok(Some(update)) if update.lines == "old\n"));
            fixture.write(previous, "old\nfinal tail\n")?;
            if extra_rotation {
                fixture.write("crewshed-20261228000000003-42.log", "old rotation\n")?;
            }
            fixture.write(FIRST, "first\n")?;
            fixture.write(second, "second\n")?;
            fixture.write(third, "third\n")?;

            let mut next = || match captured {
                Some(active) => cursor.before_snapshot(&fixture.path, active),
                None => local(&mut cursor),
            };
            assert!(matches!(next(), Ok(Some(update)) if update.lines == "final tail\n"));
            if extra_rotation {
                assert!(matches!(next(), Ok(Some(update)) if update.lines == "old rotation\n"));
            }
            let rotations = [(FIRST, "first\n"), (second, "second\n"), (third, "third\n")];
            for (name, lines) in rotations {
                if captured == Some(name) {
                    break;
                }
                assert!(matches!(next(), Ok(Some(update)) if update.lines == lines));
            }
            assert!(matches!(next(), Ok(None)));
            if let Some(active) = captured {
                assert!(cursor.snapshot(&fixture.path, Some(active.into())).is_ok());
                assert!(cursor.resume(None).is_ok());
                // The display drops the active snapshot's common prefix.
                for (name, lines) in rotations.into_iter().filter(|(name, _)| *name >= active) {
                    assert!(
                        matches!(local(&mut cursor), Ok(Some(update)) if update.log.as_deref() == Some(name) && update.lines == lines)
                    );
                }
                assert!(matches!(local(&mut cursor), Ok(None)));
            }
            fixture.write(third, "third\nappended\n")?;
            assert!(matches!(local(&mut cursor), Ok(Some(update)) if update.lines == "appended\n"));
        }
    }
    Ok(())
}

#[test]
fn a_rotation_during_the_first_snapshot_survives_immediate_disconnect() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    fixture.write("crewshed-20261226000000000-1.log", "archive\n")?;
    fixture.write(FIRST, "A\n")?;
    let mut cursor =
        Cursor::baseline(&fixture.path).map_err(|_| io::Error::other("baseline failed"))?;
    fixture.write("crewshed-20261227000000000-1.log", "before snapshot\n")?;
    let mut service = Cursor::default();
    let Ok(Some(first)) = service.poll(&fixture.path, &LogParams::default(), Some(FIRST), "s1")
    else {
        return Err(io::Error::other("missing first update"));
    };
    assert_eq!(first.lines, "A\n");
    fixture.write(FIRST, "A\ntail\n")?;
    fixture.write("crewshed-20261228000000000-1.log", "B\n")?;
    fixture.write("crewshed-20261228000000001-1.log", "C\n")?;
    fixture.write(
        "crewshed-20261227000000000-2.log",
        "restart after rollback\n",
    )?;
    assert!(cursor.snapshot(&fixture.path, first.log).is_ok());
    assert!(cursor.resume(None).is_ok());
    let mut next = || cursor.poll(&fixture.path, &LogParams::default(), None, "local");
    for lines in ["A\ntail\n", "B\n", "C\n", "restart after rollback\n"] {
        assert!(matches!(next(), Ok(Some(update)) if update.lines == lines));
    }
    assert!(matches!(next(), Ok(None)));
    Ok(())
}

#[test]
fn an_empty_snapshot_does_not_consume_files_created_before_it_arrives() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    let mut cursor =
        Cursor::baseline(&fixture.path).map_err(|_| io::Error::other("baseline failed"))?;
    fixture.write(FIRST, "first\n")?;
    fixture.write(LAST, "last\n")?;
    assert!(cursor.snapshot(&fixture.path, None).is_ok());
    assert!(cursor.resume(None).is_ok());
    let mut next = || cursor.poll(&fixture.path, &LogParams::default(), None, "local");
    assert!(matches!(next(), Ok(Some(update)) if update.lines == "first\n"));
    assert!(matches!(next(), Ok(Some(update)) if update.lines == "last\n"));
    assert!(matches!(next(), Ok(None)));
    Ok(())
}

#[test]
fn an_initial_offline_read_still_starts_at_the_latest_after_an_empty_baseline() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    let mut cursor =
        Cursor::baseline(&fixture.path).map_err(|_| io::Error::other("baseline failed"))?;
    fixture.write(FIRST, "first\n")?;
    fixture.write(LAST, "last\n")?;
    let mut next = || cursor.poll(&fixture.path, &LogParams::default(), None, "local");
    assert!(matches!(next(), Ok(Some(update)) if update.lines == "last\n"));
    assert!(matches!(next(), Ok(None)));
    Ok(())
}

#[test]
fn a_delayed_worker_drains_rotations_after_the_captured_active_name() -> io::Result<()> {
    use super::Cursor;
    use crate::params::LogParams;

    let fixture = Fixture::new()?;
    fixture.write(FIRST, "A\n")?;
    let captured = FIRST;
    fixture.write("crewshed-20261228000000000-1.log", "B\n")?;
    fixture.write("crewshed-20261228000000000-2.log", "previous core\n")?;
    let current = "crewshed-20261228000000001-1.log";
    fixture.write(current, "C\n")?;
    let mut cursor = Cursor::default();
    let mut next = |active| cursor.poll(&fixture.path, &LogParams::default(), Some(active), "s1");
    assert!(matches!(next(captured), Ok(Some(update)) if update.lines == "A\n"));
    assert!(matches!(next(current), Ok(Some(update)) if update.lines == "B\n"));
    assert!(matches!(next(current), Ok(Some(update)) if update.lines == "C\n"));
    assert!(matches!(next(current), Ok(None)));
    Ok(())
}
