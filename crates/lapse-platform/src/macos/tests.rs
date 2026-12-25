use super::*;
use crate::Comparison;
use objc2_foundation::{NSURL, NSURLBookmarkCreationOptions};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use tempfile::TempDir;

struct Fixture {
    base: PathBuf,
    dir: ApprovedDir,
    file: PathBuf,
    staging: PathBuf,
    _temp: TempDir,
}

fn fixture() -> Fixture {
    let temp = tempfile::Builder::new()
        .prefix("lapse-test-")
        .tempdir()
        .unwrap();
    let base = temp.path().canonicalize().unwrap();
    let dir = base.join("approved");
    fs::create_dir(&dir).unwrap();
    let file = dir.join("lapse-test-file.txt");
    fs::write(&file, "tracked").unwrap();
    Fixture {
        dir: ApprovedDir::approve(&dir).unwrap(),
        file,
        staging: base.join("staging"),
        base,
        _temp: temp,
    }
}

fn run(command: &str, args: &[&str]) {
    let output = Command::new(command).args(args).output().unwrap();
    assert!(output.status.success(), "{command} {args:?}: {output:?}");
}

/// Moves this test's own item back out of Trash.
fn take_back(location: &Path, to: &Path) {
    fs::rename(location, to)
        .unwrap_or_else(|e| panic!("LEFT IN TRASH: {} ({e})", location.display()));
}

macro_rules! assert_rejected {
    ($result:expr, $reason:pat) => {
        let result = $result;
        assert!(matches!(result, Err($reason)), "{result:?}");
    };
}

// Identity

#[test]
fn untouched_file_is_the_same() {
    let f = fixture();
    let before = identify(&f.file, &f.dir).unwrap();
    let after = identify(&f.file, &f.dir).unwrap();
    assert_eq!(before.compare(&after), Comparison::Same);
}

#[test]
fn renamed_file_is_the_same() {
    let f = fixture();
    let before = identify(&f.file, &f.dir).unwrap();
    let renamed = f.dir.path.join("renamed.txt");
    fs::rename(&f.file, &renamed).unwrap();
    let after = identify(&renamed, &f.dir).unwrap();
    assert_eq!(before.compare(&after), Comparison::Same);
}

#[test]
fn edited_file_has_changed_content() {
    let f = fixture();
    let before = identify(&f.file, &f.dir).unwrap();
    fs::write(&f.file, "TRACKED").unwrap();
    let after = identify(&f.file, &f.dir).unwrap();
    assert_eq!(before.compare(&after), Comparison::ContentChanged);
}

#[test]
fn replacement_with_equal_content_is_a_different_file() {
    let f = fixture();
    let before = identify(&f.file, &f.dir).unwrap();
    let copy = f.dir.path.join("copy.txt");
    run(
        "cp",
        &["-p", f.file.to_str().unwrap(), copy.to_str().unwrap()],
    );
    fs::rename(&copy, &f.file).unwrap();
    let after = identify(&f.file, &f.dir).unwrap();
    assert_eq!(before.compare(&after), Comparison::DifferentFile);
}

#[test]
fn reused_inode_or_other_volume_is_a_different_file() {
    let f = fixture();
    let before = identify(&f.file, &f.dir).unwrap();
    let mut reused = before.clone();
    reused.id.created.1 += 1;
    assert_eq!(before.compare(&reused), Comparison::DifferentFile);
    let mut moved = before.clone();
    moved.id.volume_uuid = "other".into();
    assert_eq!(before.compare(&moved), Comparison::DifferentFile);
}

// Eligibility

#[test]
fn file_in_a_subfolder_is_eligible() {
    let f = fixture();
    let sub = f.dir.path.join("sub");
    fs::create_dir(&sub).unwrap();
    let file = sub.join("a.txt");
    fs::write(&file, "a").unwrap();
    assert!(identify(&file, &f.dir).is_ok());
}

#[test]
fn sibling_with_the_same_name_prefix_is_outside() {
    let f = fixture();
    let sibling = f.base.join("approved-not");
    fs::create_dir(&sibling).unwrap();
    let file = sibling.join("a.txt");
    fs::write(&file, "a").unwrap();
    assert_rejected!(identify(&file, &f.dir), Rejection::OutsideApprovedDir);
}

#[test]
fn parent_components_cannot_escape() {
    let f = fixture();
    fs::write(f.base.join("a.txt"), "a").unwrap();
    let path = f.dir.path.join("../a.txt");
    assert_rejected!(identify(&path, &f.dir), Rejection::OutsideApprovedDir);
}

#[test]
fn replaced_approved_directory_is_rejected() {
    let f = fixture();
    fs::rename(&f.dir.path, f.base.join("old")).unwrap();
    fs::create_dir(&f.dir.path).unwrap();
    fs::write(&f.file, "tracked").unwrap();
    assert_rejected!(identify(&f.file, &f.dir), Rejection::ApprovedDirChanged);
}

#[test]
fn symlinked_file_is_rejected() {
    let f = fixture();
    let link = f.dir.path.join("link.txt");
    symlink(&f.file, &link).unwrap();
    assert_rejected!(identify(&link, &f.dir), Rejection::Symlink);
}

#[test]
fn parent_swapped_for_a_symlink_is_rejected() {
    let f = fixture();
    let sub = f.dir.path.join("sub");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("a.txt"), "a").unwrap();
    fs::rename(&sub, f.base.join("elsewhere")).unwrap();
    symlink(f.base.join("elsewhere"), &sub).unwrap();
    assert_rejected!(identify(&sub.join("a.txt"), &f.dir), Rejection::Symlink);
}

#[test]
fn approved_directory_swapped_for_a_symlink_is_rejected() {
    let f = fixture();
    let real = f.base.join("real");
    fs::rename(&f.dir.path, &real).unwrap();
    symlink(&real, &f.dir.path).unwrap();
    assert_rejected!(identify(&f.file, &f.dir), Rejection::Symlink);
}

#[test]
fn directory_is_rejected() {
    let f = fixture();
    let sub = f.dir.path.join("sub");
    fs::create_dir(&sub).unwrap();
    assert_rejected!(identify(&sub, &f.dir), Rejection::NotRegularFile);
}

#[test]
fn pipe_is_rejected_without_blocking() {
    let f = fixture();
    let pipe = f.dir.path.join("pipe");
    run("mkfifo", &[pipe.to_str().unwrap()]);
    assert_rejected!(identify(&pipe, &f.dir), Rejection::NotRegularFile);
}

#[test]
fn file_inside_a_package_is_rejected() {
    let f = fixture();
    let app = f.dir.path.join("Test.app");
    fs::create_dir(&app).unwrap();
    fs::write(app.join("a.txt"), "a").unwrap();
    assert_rejected!(identify(&app.join("a.txt"), &f.dir), Rejection::Package);
}

#[test]
fn finder_alias_is_rejected() {
    let f = fixture();
    let alias = f.dir.path.join("alias");
    let target = NSURL::from_file_path(&f.file).unwrap();
    let options = NSURLBookmarkCreationOptions::SuitableForBookmarkFile;
    let data = target
        .bookmarkDataWithOptions_includingResourceValuesForKeys_relativeToURL_error(
            options, None, None,
        )
        .unwrap();
    NSURL::writeBookmarkData_toURL_options_error(
        &data,
        &NSURL::from_file_path(&alias).unwrap(),
        options.0,
    )
    .unwrap();
    assert_rejected!(identify(&alias, &f.dir), Rejection::Alias);
}

#[test]
fn hard_linked_file_is_rejected() {
    let f = fixture();
    fs::hard_link(&f.file, f.base.join("second-name")).unwrap();
    assert_rejected!(identify(&f.file, &f.dir), Rejection::HardLinked);
}

#[test]
fn hidden_files_and_folders_are_rejected() {
    let f = fixture();
    let dot = f.dir.path.join(".dot");
    fs::write(&dot, "a").unwrap();
    assert_rejected!(identify(&dot, &f.dir), Rejection::Hidden);

    let sub = f.dir.path.join(".sub");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("a.txt"), "a").unwrap();
    assert_rejected!(identify(&sub.join("a.txt"), &f.dir), Rejection::Hidden);

    run("chflags", &["hidden", f.file.to_str().unwrap()]);
    assert_rejected!(identify(&f.file, &f.dir), Rejection::Hidden);
}

#[test]
fn trash_and_cloud_folders_cannot_be_approved() {
    let f = fixture();
    for (folder, in_trash) in [
        (".Trash", true),
        ("Library/Mobile Documents/x", false),
        ("Library/CloudStorage/x", false),
    ] {
        let path = f.base.join(folder);
        fs::create_dir_all(&path).unwrap();
        let result = ApprovedDir::approve(&path);
        assert!(
            match result {
                Err(Rejection::InTrash) => in_trash,
                Err(Rejection::CloudManaged) => !in_trash,
                _ => false,
            },
            "{folder}: {result:?}"
        );
    }
}

#[test]
fn missing_file_reports_not_found() {
    let f = fixture();
    let result = identify(&f.dir.path.join("none"), &f.dir);
    assert!(matches!(&result, Err(Rejection::Io(e)) if e.kind() == io::ErrorKind::NotFound));
}

#[test]
#[ignore = "mounts its own disk images"]
fn disk_images_are_unsupported_volumes() {
    let f = fixture();
    for format in ["APFS", "HFS+"] {
        let image = f.base.join(format!("{format}.dmg"));
        let mount = f.base.join(format);
        fs::create_dir(&mount).unwrap();
        let (image, mount_str) = (image.to_str().unwrap(), mount.to_str().unwrap());
        run(
            "hdiutil",
            &[
                "create",
                "-size",
                "20m",
                "-fs",
                format,
                "-volname",
                "LapseTest",
                image,
            ],
        );
        run(
            "hdiutil",
            &["attach", "-nobrowse", "-mountpoint", mount_str, image],
        );
        let result = ApprovedDir::approve(&mount);
        run("hdiutil", &["detach", "-force", mount_str]);
        assert_rejected!(result, Rejection::UnsupportedVolume);
    }
}

// Removal that never reaches Trash

/// Runs a removal, calling `interfere` at `step`.
fn remove_with(f: &Fixture, step: Step, mut interfere: impl FnMut()) -> Removal {
    let expected = identify(&f.file, &f.dir).unwrap();
    remove(&f.file, &f.dir, &expected, &f.staging, &mut |at| {
        if at == step {
            interfere();
        }
    })
}

#[test]
fn edited_file_is_not_removed() {
    let f = fixture();
    let expected = identify(&f.file, &f.dir).unwrap();
    fs::write(&f.file, "edited!").unwrap();
    let result = move_to_trash(&f.file, &f.dir, &expected, &f.staging);
    assert!(
        matches!(result, Removal::NotRemoved(Reason::ContentChanged)),
        "{result:?}"
    );
    assert_eq!(fs::read_to_string(&f.file).unwrap(), "edited!");
    assert!(!f.staging.exists());
}

#[test]
fn file_replaced_after_the_check_is_put_back() {
    let f = fixture();
    let kept = f.dir.path.join("kept.txt");
    let result = remove_with(&f, Step::Checked, || {
        fs::rename(&f.file, &kept).unwrap();
        fs::write(&f.file, "newcomer").unwrap();
    });
    assert!(
        matches!(result, Removal::NotRemoved(Reason::DifferentFile)),
        "{result:?}"
    );
    assert_eq!(fs::read_to_string(&f.file).unwrap(), "newcomer");
    assert_eq!(fs::read_to_string(&kept).unwrap(), "tracked");
    assert!(!f.staging.exists());
}

#[test]
fn file_edited_after_the_check_is_put_back() {
    let f = fixture();
    let result = remove_with(&f, Step::Checked, || fs::write(&f.file, "edited!").unwrap());
    assert!(
        matches!(result, Removal::NotRemoved(Reason::ContentChanged)),
        "{result:?}"
    );
    assert_eq!(fs::read_to_string(&f.file).unwrap(), "edited!");
}

#[test]
fn put_back_never_overwrites() {
    let f = fixture();
    let staged = f.staging.join(f.file.file_name().unwrap());
    let result = remove_with(&f, Step::Staged, || {
        fs::write(&staged, "edited!").unwrap();
        fs::write(&f.file, "newcomer").unwrap();
    });
    let Removal::Stranded {
        location,
        reason: Reason::ContentChanged,
    } = result
    else {
        panic!("{result:?}");
    };
    assert_eq!(fs::read_to_string(&location).unwrap(), "edited!");
    assert_eq!(fs::read_to_string(&f.file).unwrap(), "newcomer");
}

#[test]
fn locked_file_is_not_removed() {
    let f = fixture();
    run("chflags", &["uchg", f.file.to_str().unwrap()]);
    let expected = identify(&f.file, &f.dir).unwrap();
    let result = move_to_trash(&f.file, &f.dir, &expected, &f.staging);
    run("chflags", &["nouchg", f.file.to_str().unwrap()]);
    assert!(
        matches!(result, Removal::NotRemoved(Reason::Io(_))),
        "{result:?}"
    );
    assert!(f.file.exists());
}

#[test]
fn existing_staging_folder_is_refused() {
    let f = fixture();
    fs::create_dir(&f.staging).unwrap();
    let expected = identify(&f.file, &f.dir).unwrap();
    let result = move_to_trash(&f.file, &f.dir, &expected, &f.staging);
    assert!(
        matches!(result, Removal::NotRemoved(Reason::Io(_))),
        "{result:?}"
    );
    assert!(f.file.exists());
}

#[test]
fn failed_trash_keeps_the_file() {
    let f = fixture();
    // A read-only staging folder blocks both the move to Trash and putting the file back.
    let result = remove_with(&f, Step::Verified, || {
        fs::set_permissions(&f.staging, fs::Permissions::from_mode(0o500)).unwrap();
    });
    fs::set_permissions(&f.staging, fs::Permissions::from_mode(0o700)).unwrap();
    let Removal::Stranded {
        location,
        reason: Reason::TrashFailed(_),
    } = result
    else {
        panic!("{result:?}");
    };
    assert_eq!(fs::read_to_string(location).unwrap(), "tracked");
}

// Real Trash

#[test]
#[ignore = "moves its own files through the real Trash"]
fn tracked_file_reaches_trash_and_comes_back() {
    let f = fixture();
    let expected = identify(&f.file, &f.dir).unwrap();
    let result = move_to_trash(&f.file, &f.dir, &expected, &f.staging);
    let Removal::Trashed { location } = result else {
        panic!("{result:?}");
    };
    take_back(&location, &f.file);
    assert!(!f.staging.exists());
    let restored = identify(&f.file, &f.dir).unwrap();
    assert_eq!(expected.compare(&restored), Comparison::Same);
}

#[test]
#[ignore = "moves its own files through the real Trash"]
fn wrong_item_in_trash_is_reported() {
    let f = fixture();
    let staged = f.staging.join(f.file.file_name().unwrap());
    let kept = f.base.join("kept.txt");
    let result = remove_with(&f, Step::Verified, || {
        // Swapping inside the private staging folder is the only way left to fool the move.
        fs::rename(&staged, &kept).unwrap();
        fs::write(&staged, "newcomer").unwrap();
    });
    let Removal::WrongItem { location } = result else {
        panic!("{result:?}");
    };
    let back = f.base.join("back.txt");
    take_back(&location, &back);
    assert_eq!(fs::read_to_string(back).unwrap(), "newcomer");
    assert_eq!(fs::read_to_string(kept).unwrap(), "tracked");
}

/// Another thread keeps swapping the tracked file with a decoy. Each round swaps more slowly,
/// so swaps land before, during and after every step of the removal.
#[test]
#[ignore = "moves its own files through the real Trash"]
fn swapping_never_trashes_the_wrong_file() {
    const ROUNDS: u32 = 300;
    let f = fixture();
    let decoy = f.dir.path.join("lapse-test-decoy.txt");
    let back = f.base.join("back.txt");
    let (mut trashed, mut refused, mut caught, mut stranded) = (0, 0, 0, 0);
    for round in 0..ROUNDS {
        let pause = std::time::Duration::from_micros(u64::from(round) * 10);
        fs::write(&f.file, "tracked").unwrap();
        fs::write(&decoy, "decoy").unwrap();
        let expected = identify(&f.file, &f.dir).unwrap();
        let (stop, count) = (AtomicBool::new(false), AtomicU64::new(0));
        let result = std::thread::scope(|s| {
            s.spawn(|| {
                while !stop.load(SeqCst) {
                    if rename_swap(&f.file, &decoy) {
                        count.fetch_add(1, SeqCst);
                    }
                    std::thread::sleep(pause);
                }
            });
            // After two swaps the tracked file is back in place.
            while count.load(SeqCst) < 2 {
                std::hint::spin_loop();
            }
            let mut staged = false;
            let result = remove(&f.file, &f.dir, &expected, &f.staging, &mut |step| {
                staged |= step == Step::Staged;
            });
            stop.store(true, SeqCst);
            if staged && matches!(result, Removal::NotRemoved(_) | Removal::Stranded { .. }) {
                caught += 1;
            }
            result
        });
        match result {
            Removal::Trashed { location } => {
                take_back(&location, &back);
                assert_eq!(
                    u128::from(fs::metadata(&back).unwrap().ino()),
                    expected.id.inode
                );
                trashed += 1;
            }
            Removal::NotRemoved(_) => refused += 1,
            Removal::Stranded { location, .. } => {
                fs::rename(location, &back).unwrap();
                fs::remove_dir(&f.staging).unwrap();
                stranded += 1;
            }
            Removal::WrongItem { location } | Removal::Unverified { location, .. } => {
                take_back(&location, &back);
                panic!("wrong item reached Trash");
            }
        }
        for path in [&f.file, &decoy, &back] {
            let _ = fs::remove_file(path);
        }
    }
    println!("trashed={trashed} refused={refused} caught_in_staging={caught} stranded={stranded}");
    assert!(trashed > 0 && caught > 0, "the race was not exercised");
}

fn rename_swap(a: &Path, b: &Path) -> bool {
    let [a, b] = [a, b].map(|p| std::ffi::CString::new(p.to_str().unwrap()).unwrap());
    // SAFETY: both pointers are valid NUL-terminated strings for the whole call.
    unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) == 0 }
}

// Detection and recovery

#[test]
fn renamed_or_edited_file_does_not_look_new() {
    let f = fixture();
    let first = added_at(&f.file).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    fs::write(&f.file, "edited").unwrap();
    let renamed = f.dir.path.join("renamed.txt");
    fs::rename(&f.file, &renamed).unwrap();
    assert_eq!(added_at(&renamed).unwrap(), first);
}

#[test]
fn move_exclusive_never_replaces() {
    let f = fixture();
    let other = f.base.join("other.txt");
    fs::write(&other, "other").unwrap();
    assert!(move_exclusive(&f.file, &other).is_err());
    assert_eq!(fs::read_to_string(&other).unwrap(), "other");
    move_exclusive(&f.file, &f.base.join("free.txt")).unwrap();
    assert!(!f.file.exists());
}

#[test]
fn strange_names_reach_trash_and_come_back() {
    for name in [
        "new\nline.txt",
        "\u{202e}gpj.exe",
        "a&b<c>\"d'.pdf",
        "-rf",
        "100%25 👩‍💻.png",
    ] {
        let f = fixture();
        let file = f.dir.path.join(name);
        fs::rename(&f.file, &file).unwrap();
        let expected = identify(&file, &f.dir).unwrap();
        match move_to_trash(&file, &f.dir, &expected, &f.staging) {
            Removal::Trashed { location } => take_back(&location, &file),
            other => panic!("{name:?}: {other:?}"),
        }
        assert_eq!(identify(&file, &f.dir).unwrap(), expected);
    }
}
