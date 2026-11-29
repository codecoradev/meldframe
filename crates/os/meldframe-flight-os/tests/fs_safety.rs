//! The store against what is planted in its folder: permissions, links, a pipe, strays, an unreadable run.

mod common;

use meldframe_flight::{RunId, Store};
use meldframe_flight_os::FsStore;

#[cfg(unix)]
fn mode(path: &std::path::Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .expect("metadata")
        .permissions()
        .mode()
        & 0o777
}

#[cfg(unix)]
#[test]
fn folders_are_private_and_files_are_private() {
    let parent = common::folder("perm");
    let root = parent.join("flight").join("runs");
    let mut s = FsStore::open(&root).expect("open");
    let run = RunId::from_start(1);
    s.create_run(&run).expect("create");
    s.write(&run, "meta.json", b"{}").expect("write");
    s.append(&run, "events.jsonl", b"a\n").expect("append");
    assert_eq!(
        mode(&parent.join("flight")),
        0o700,
        "a parent made for the store"
    );
    assert_eq!(mode(&root), 0o700);
    assert_eq!(mode(&root.join(run.as_str())), 0o700);
    assert_eq!(mode(&root.join(run.as_str()).join("meta.json")), 0o600);
    assert_eq!(mode(&root.join(run.as_str()).join("events.jsonl")), 0o600);
}

#[cfg(unix)]
#[test]
fn a_planted_link_is_neither_written_nor_appended_nor_read_and_its_target_is_left_alone() {
    let dir = common::folder("link");
    let mut s = FsStore::open(&dir).expect("open");
    let run = RunId::from_start(1);
    s.create_run(&run).expect("create");
    let victim = dir.join("victim.txt");
    std::fs::write(&victim, b"the owner's file").expect("victim");
    for name in ["meta.json", "events.jsonl"] {
        std::os::unix::fs::symlink(&victim, dir.join(run.as_str()).join(name)).expect("link");
    }
    assert!(s.write(&run, "meta.json", b"overwritten").is_err());
    assert!(s.append(&run, "events.jsonl", b"appended").is_err());
    assert!(s.read(&run, "events.jsonl").is_err());
    assert_eq!(std::fs::read(&victim).expect("victim"), b"the owner's file");
    assert!(
        s.files(&run).expect("files").is_empty(),
        "a link is not a file of the run"
    );
}

#[cfg(unix)]
#[test]
fn a_run_folder_that_is_a_link_is_not_a_run_and_is_not_written_through() {
    let dir = common::folder("link-run");
    let elsewhere = common::folder("link-run-elsewhere");
    std::os::unix::fs::symlink(&elsewhere, dir.join(RunId::from_start(5).as_str())).expect("link");
    let mut s = FsStore::open(&dir).expect("open");
    assert!(s.runs().expect("runs").is_empty());
    assert!(s.write(&RunId::from_start(5), "meta.json", b"x").is_err());
    assert!(
        s.append(&RunId::from_start(5), "events.jsonl", b"x")
            .is_err()
    );
    assert!(s.delete_run(&RunId::from_start(5)).is_err());
    assert!(
        std::fs::read_dir(&elsewhere).expect("dir").next().is_none(),
        "nothing went through the link"
    );
}

#[cfg(unix)]
#[test]
fn a_pipe_planted_under_a_name_of_the_store_is_refused_without_waiting() {
    let dir = common::folder("fifo");
    let mut s = FsStore::open(&dir).expect("open");
    let run = RunId::from_start(1);
    s.create_run(&run).expect("create");
    let fifo = dir.join(run.as_str()).join("events.jsonl");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .is_ok_and(|s| s.success());
    if !made {
        println!("SKIPPED: no mkfifo here");
        return;
    }
    assert!(
        s.read(&run, "events.jsonl").is_err(),
        "read of a pipe does not block"
    );
    assert!(
        s.append(&run, "events.jsonl", b"x").is_err(),
        "append to a pipe does not block"
    );
    assert!(s.write(&run, "events.jsonl", b"x").is_err());
}

#[test]
fn a_stray_folder_in_a_run_does_not_make_the_listing_or_the_delete_fail() {
    let dir = common::folder("stray");
    let mut s = FsStore::open(&dir).expect("open");
    let run = RunId::from_start(1);
    s.create_run(&run).expect("create");
    s.write(&run, "meta.json", b"{}").expect("write");
    let stray = dir.join(run.as_str()).join("stray");
    std::fs::create_dir_all(stray.join("deeper")).expect("stray");
    std::fs::write(stray.join("deeper").join("f"), b"x").expect("file");
    assert_eq!(
        s.runs().expect("runs")[0].bytes,
        2,
        "only the files of the run count"
    );
    s.delete_run(&run).expect("delete");
    assert!(s.runs().expect("runs").is_empty());
    assert!(!dir.join(run.as_str()).exists());
}

#[cfg(unix)]
#[test]
fn a_run_that_cannot_be_read_is_listed_with_no_bytes_and_does_not_stop_the_listing() {
    use std::os::unix::fs::PermissionsExt;
    let dir = common::folder("unreadable");
    let mut s = FsStore::open(&dir).expect("open");
    for n in [1, 2] {
        s.create_run(&RunId::from_start(n)).expect("create");
        s.write(&RunId::from_start(n), "meta.json", b"{}")
            .expect("write");
    }
    let locked = dir.join(RunId::from_start(1).as_str());
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).expect("chmod");
    let readable = std::fs::read_dir(&locked).is_ok();
    if readable {
        // The tests run as an account that ignores permissions (root): there is nothing to see.
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).expect("chmod");
        println!("SKIPPED: this account reads a folder with mode 000");
        return;
    }
    let runs = s.runs().expect("the listing goes on");
    assert_eq!(runs.len(), 2);
    assert_eq!(
        runs.iter()
            .find(|r| r.id == RunId::from_start(1))
            .expect("run 1")
            .bytes,
        0
    );
    assert_eq!(s.unreadable_runs(), [RunId::from_start(1)]);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).expect("chmod");
}
