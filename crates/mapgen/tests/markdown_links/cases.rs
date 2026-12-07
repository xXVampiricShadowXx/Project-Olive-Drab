use super::{anchors, validate};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

struct TempRepo(PathBuf);

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn with_repo(files: &[(&str, &str)], check: impl FnOnce(&Path)) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let repo = loop {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("olive-links-{}-{id}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => break TempRepo(path),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => panic!("creating {}: {e}", path.display()),
        }
    };
    for (name, contents) in files {
        fs::write(repo.0.join(name), contents).unwrap();
    }
    check(&repo.0);
}

#[test]
fn heading_anchors_duplicates_and_explicit_ids() {
    let text = concat!(
        "# Common Actions & Their Effects\n",
        "## Repeat\n## Repeat\n",
        "## Zażółć e\u{301}—[A_B](#repeat) <em>ΓΟΣ</em>™\n",
        "<a id=\"legacy-fragment\"></a>\n",
        "```markdown\n# Not a heading\n```\n",
    );
    let expected = [
        "common-actions--their-effects",
        "repeat",
        "repeat-1",
        "legacy-fragment",
        "zażółć-e\u{301}a_b-γος",
    ];
    assert_eq!(
        anchors(text),
        expected.into_iter().map(String::from).collect()
    );
}

#[test]
fn relative_and_same_file_fragments_are_checked() {
    let files = [
        ("target.md", "# Current source\n"),
        (
            "index.md",
            "# Entry\n[Local](#entry)\n[Source](target.md#current-source)\n",
        ),
    ];
    with_repo(&files, |root| {
        assert_eq!(validate(root), Vec::<String>::new());
        fs::write(root.join("index.md"), "[Broken](target.md#missing)\n").unwrap();
        assert!(validate(root)[0].contains("missing fragment"));
    });
}

#[test]
fn redirect_preserves_old_fragment_and_points_to_new_source() {
    let files = [
        ("new.md", "# Renamed section\n"),
        (
            "old.md",
            "# Old section\n[Current](new.md#renamed-section)\n",
        ),
        ("index.md", "[Bookmark](old.md#old-section)\n"),
    ];
    with_repo(&files, |root| {
        assert_eq!(validate(root), Vec::<String>::new())
    });
}

#[test]
fn missing_paths_and_repository_escape_fail_closed() {
    with_repo(
        &[(
            "index.md",
            "[Absent](missing.md)\n[Escape](../outside.md)\n",
        )],
        |root| {
            let failures = validate(root);
            assert_eq!(failures.len(), 2, "{failures:?}");
            assert!(failures.iter().any(|e| e.contains("missing target")));
            assert!(failures.iter().any(|e| e.contains("escapes repository")));
        },
    );
}

#[test]
fn percent_encoded_paths_and_fragments_and_external_links() {
    let files = [
        ("with space.md", "# Source\n"),
        (
            "index.md",
            concat!(
                "[Encoded](with%20space.md#%73ource)\n",
                "[External](https://example.org/absent#unknown)\n",
            ),
        ),
    ];
    with_repo(&files, |root| {
        assert_eq!(validate(root), Vec::<String>::new())
    });
}

#[cfg(unix)]
#[test]
fn symlink_to_an_external_target_is_reported_as_an_escape() {
    with_repo(&[("outside.md", "# Outside")], |outer| {
        let root = outer.join("docs");
        fs::create_dir(&root).unwrap();
        std::os::unix::fs::symlink(outer, root.join("linked")).unwrap();
        fs::write(root.join("index.md"), "[Outside](linked/outside.md)").unwrap();
        let failures = validate(&root);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].contains("escapes repository"));
        std::os::unix::fs::symlink(outer.join("outside.md"), root.join("external.md")).unwrap();
        assert!(
            validate(&root)
                .iter()
                .any(|error| error.contains("does not resolve inside repository"))
        );
    });
}
