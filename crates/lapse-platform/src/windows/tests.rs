use super::*;
use crate::Comparison;
use std::process::Command;

struct Fixture {
    _temp: tempfile::TempDir,
    base: PathBuf,
    approved: ApprovedDir,
}

fn fixture() -> Fixture {
    let temp = tempfile::tempdir().unwrap();
    let base = real_path(temp.path()).unwrap();
    let folder = base.join("Downloads");
    fs::create_dir(&folder).unwrap();
    Fixture {
        _temp: temp,
        base,
        approved: ApprovedDir::approve(&folder).unwrap(),
    }
}

impl Fixture {
    fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.approved.path.join(name);
        fs::write(&path, text).unwrap();
        path
    }
    fn identify(&self, path: &Path) -> Result<FileIdentity, Rejection> {
        identify(path, &self.approved)
    }
}

fn cmd(args: &[&str]) {
    let output = Command::new("cmd").arg("/C").args(args).output().unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

#[test]
fn identity_follows_a_rename_and_notices_an_edit() {
    let f = fixture();
    let path = f.file("a.txt", "one");
    let before = f.identify(&path).unwrap();
    assert_eq!(
        before.compare(&f.identify(&path).unwrap()),
        Comparison::Same
    );

    let renamed = f.approved.path.join("b.txt");
    fs::rename(&path, &renamed).unwrap();
    assert_eq!(
        before.compare(&f.identify(&renamed).unwrap()),
        Comparison::Same
    );

    fs::write(&renamed, "longer").unwrap();
    assert_eq!(
        before.compare(&f.identify(&renamed).unwrap()),
        Comparison::ContentChanged
    );
}

#[test]
fn replacement_with_equal_content_is_a_different_file() {
    let f = fixture();
    let path = f.file("a.txt", "one");
    let before = f.identify(&path).unwrap();
    // The old file stays, so Windows cannot reuse its number.
    fs::rename(&path, f.base.join("old.txt")).unwrap();
    f.file("a.txt", "one");
    assert_eq!(
        before.compare(&f.identify(&path).unwrap()),
        Comparison::DifferentFile
    );
}

#[test]
fn paths_outside_the_folder_are_rejected() {
    let f = fixture();
    fs::write(f.base.join("secret.txt"), "x").unwrap();
    for path in [
        f.base.join("secret.txt"),
        f.approved.path.join("..").join("secret.txt"),
        f.approved.path.clone(),
    ] {
        assert!(
            matches!(f.identify(&path), Err(Rejection::OutsideApprovedDir)),
            "{path:?}"
        );
    }
}

#[test]
fn links_and_special_items_are_rejected() {
    let f = fixture();
    let dir = f.approved.path.join("dir");
    fs::create_dir(&dir).unwrap();
    assert!(matches!(f.identify(&dir), Err(Rejection::NotRegularFile)));

    let hard = f.file("hard.txt", "x");
    fs::hard_link(&hard, f.base.join("other-name.txt")).unwrap();
    assert!(matches!(f.identify(&hard), Err(Rejection::HardLinked)));

    let hidden = f.file("hidden.txt", "x");
    cmd(&["attrib", "+h", text(&hidden)]);
    assert!(matches!(f.identify(&hidden), Err(Rejection::Hidden)));

    let shortcut = f.file("App.LNK", "x");
    assert!(matches!(f.identify(&shortcut), Err(Rejection::Alias)));

    // A junction works without special rights.
    let outside = f.base.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("a.txt"), "x").unwrap();
    let junction = f.approved.path.join("junction");
    cmd(&["mklink", "/J", text(&junction), text(&outside)]);
    assert!(matches!(f.identify(&junction), Err(Rejection::Symlink)));
    assert!(matches!(
        f.identify(&junction.join("a.txt")),
        Err(Rejection::Symlink)
    ));
}

#[test]
fn replaced_folder_is_rejected() {
    let f = fixture();
    fs::rename(&f.approved.path, f.base.join("moved")).unwrap();
    fs::create_dir(&f.approved.path).unwrap();
    let path = f.file("a.txt", "x");
    assert!(matches!(
        f.identify(&path),
        Err(Rejection::ApprovedDirChanged)
    ));
}

#[test]
fn missing_file_reports_not_found() {
    let f = fixture();
    let result = f.identify(&f.approved.path.join("none.txt"));
    assert!(matches!(result, Err(Rejection::Io(e)) if e.kind() == io::ErrorKind::NotFound));
}

#[test]
fn file_in_use_is_noticed_and_not_removed() {
    let f = fixture();
    let path = f.file("a.txt", "x");
    let expected = f.identify(&path).unwrap();
    let writer = OpenOptions::new().append(true).open(&path).unwrap();
    assert!(is_being_written(&path));
    let removal = move_to_trash(&path, &f.approved, &expected, Path::new(""));
    assert!(
        matches!(removal, Removal::NotRemoved(Reason::Io(_))),
        "{removal:?}"
    );
    drop(writer);
    assert!(!is_being_written(&path));
    assert!(path.exists());
}

#[test]
fn edited_or_replaced_file_is_not_removed() {
    let f = fixture();
    let path = f.file("a.txt", "x");
    let expected = f.identify(&path).unwrap();
    fs::write(&path, "changed").unwrap();
    assert!(matches!(
        move_to_trash(&path, &f.approved, &expected, Path::new("")),
        Removal::NotRemoved(Reason::ContentChanged)
    ));
    fs::rename(&path, f.base.join("old.txt")).unwrap();
    f.file("a.txt", "x");
    assert!(matches!(
        move_to_trash(&path, &f.approved, &expected, Path::new("")),
        Removal::NotRemoved(Reason::DifferentFile)
    ));
    assert!(path.exists());
}

#[test]
fn tracked_file_reaches_the_recycle_bin_and_comes_back() {
    let f = fixture();
    let path = f.file("a ünï.txt", "keep me");
    let expected = f.identify(&path).unwrap();
    let location = match move_to_trash(&path, &f.approved, &expected, Path::new("")) {
        Removal::Trashed { location } => location,
        other => panic!("{other:?}"),
    };
    assert!(!path.exists());
    assert!(is_in_recycle_bin(&location), "{location:?}");
    let name = location.file_name().unwrap().to_str().unwrap();
    let note = location.with_file_name(name.replacen("$R", "$I", 1));
    assert!(note.exists(), "{note:?}");

    move_exclusive(&location, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "keep me");
    assert_eq!(
        expected.compare(&f.identify(&path).unwrap()),
        Comparison::Same
    );
    assert!(!note.exists());
}

#[test]
fn wrong_item_in_the_recycle_bin_is_reported() {
    let f = fixture();
    let path = f.file("a.txt", "mine");
    let expected = f.identify(&path).unwrap();
    let removal = remove(&path, &f.approved, &expected, &mut || {
        fs::rename(&path, f.base.join("mine.txt")).unwrap();
        fs::write(&path, "another").unwrap();
    });
    let Removal::WrongItem { location } = removal else {
        panic!("{removal:?}")
    };
    // It can still come back.
    move_exclusive(&location, &path).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "another");
}

#[test]
fn move_exclusive_never_replaces() {
    let f = fixture();
    let (a, b) = (f.file("a.txt", "a"), f.file("b.txt", "b"));
    assert!(move_exclusive(&a, &b).is_err());
    assert_eq!(fs::read_to_string(&a).unwrap(), "a");
    assert_eq!(fs::read_to_string(&b).unwrap(), "b");
}

#[test]
fn renamed_or_edited_file_does_not_look_new() {
    let f = fixture();
    let path = f.file("a.txt", "x");
    let added = added_at(&path).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(50));
    fs::write(&path, "edited").unwrap();
    let renamed = f.approved.path.join("b.txt");
    fs::rename(&path, &renamed).unwrap();
    assert_eq!(added_at(&renamed).unwrap(), added);
}

#[test]
fn places_that_other_programs_manage_cannot_be_approved() {
    let bin = Path::new(r"C:\$Recycle.Bin");
    assert!(matches!(check_location(bin), Err(Rejection::InTrash)));
    // A network path, even to this computer.
    assert!(ApprovedDir::approve(Path::new(r"\\localhost\C$\Windows")).is_err());
}

#[test]
fn file_that_a_viewer_holds_is_in_use_but_not_being_written() {
    let f = fixture();
    let path = f.file("a.mp4", "x");
    assert!(!is_in_use(&path));
    let viewer = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(&path)
        .unwrap();
    assert!(is_in_use(&path));
    assert!(!is_being_written(&path));
    drop(viewer);
    assert!(!is_in_use(&path));
}
