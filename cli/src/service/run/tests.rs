use super::*;

/// `frames + 1` frames of the stack, each with an array of 64 KiB that lives across
/// the next.
fn deep(frames: usize) -> usize {
    let frame = [1_u8; 64 * 1024];
    // by reference, so that the array is not copied
    std::hint::black_box(&frame);
    if frames == 0 {
        return usize::from(frame[0]);
    }
    deep(frames - 1) + usize::from(frame[frame.len() - 1])
}

#[test]
fn the_core_works_on_a_stack_of_a_size_of_its_own() {
    // 36 frames. they are 2.25 MiB where a frame holds its array once, more than the
    // 2 MiB of a test thread and the 1 MiB of a Windows main thread. a debug build
    // can hold it twice, and the core's 8 MiB takes even the 6.75 MiB of three times
    assert_eq!(on_core_stack(|| deep(35)).unwrap().unwrap(), 36);
    assert_eq!(STACK_BYTES, 8 * 1024 * 1024);
    let name = on_core_stack(|| std::thread::current().name().map(str::to_string));
    assert_eq!(name.unwrap().unwrap().as_deref(), Some("core"));
}

#[test]
fn a_fault_of_the_core_is_an_error_and_not_an_abort_of_the_caller() {
    let fault = on_core_stack(|| panic!("test")).unwrap();
    assert!(fault.is_err());
}

#[test]
fn a_run_id_is_16_hexadecimal_digits_that_change() {
    let first = run_id();
    assert_eq!(first.len(), super::super::operations::RUN_ID_DIGITS);
    assert!(first.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_ne!(first, run_id());
}

#[test]
fn an_unusable_token_store_gives_the_reason_the_fix_and_exit_12() {
    let failure = unusable(&StoreError::new("it is locked"));
    assert_eq!(failure.code, 12);
    assert!(
        failure.message.contains("it is locked"),
        "{}",
        failure.message
    );
    assert!(
        failure.next_step.contains("start the core again") || failure.next_step.contains("Run the"),
        "{}",
        failure.next_step
    );
}

/// the core's folders are the account's, as a client's are: those that the app's agent
/// uses for a user whose environment is as Windows or macOS set it, and the same for a
/// core whose environment was changed.
#[cfg(any(target_os = "macos", windows))]
#[test]
fn the_cores_folders_are_the_accounts() {
    /// what makes a run of this test print its folders rather than compare them.
    const PRINT: &str = "CREWSHED_TEST_PRINT_ROOTS";
    let (_, roots) = folders(None).unwrap();
    let said = format!("roots: {roots:?}");
    if std::env::var_os(PRINT).is_some() {
        println!("{said}");
        return;
    }
    assert_eq!(roots, Roots::of_this_host().unwrap());

    let (_, module) = module_path!().split_once("::").unwrap();
    let name = format!("{module}::the_cores_folders_are_the_accounts");
    let elsewhere = std::env::temp_dir().join("crewshed-no-such-folder");
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    child
        .args(["--exact", &name, "--nocapture"])
        .env(PRINT, "1");
    for variable in ["HOME", "LOCALAPPDATA", "APPDATA", "USERPROFILE", "HOMEPATH"] {
        child.env(variable, &elsewhere);
    }
    let ran = child.output().unwrap();
    let out = String::from_utf8_lossy(&ran.stdout);
    assert!(out.contains(&said), "{said}\n{ran:?}");
}
