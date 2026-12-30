use std::{
    ffi::OsStr,
    fs,
    io::Write,
    path::Path,
    process::{Command, Output},
    time::{Duration, UNIX_EPOCH},
};

fn run(directory: &Path, arguments: &[impl AsRef<OsStr>]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_stata-linter"))
        .current_dir(directory)
        .args(arguments)
        .output()
        .expect("failed to run stata-linter")
}

#[test]
fn help_documents_an_optional_file_or_directory() {
    let directory = tempfile::tempdir().unwrap();
    let output = run(directory.path(), &["fmt", "--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("Format Stata files in place"));
    assert!(help.contains("--dry-run"));
    assert!(help.contains("File or directory to format"));
    assert!(help.contains("case-insensitive"));
    assert!(help.contains("names starting with a dot"));
    assert!(help.contains("[default: .]"));
    assert!(
        help.lines()
            .any(|line| line == "Usage: stata-linter fmt [OPTIONS] [PATH]")
    );
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[test]
fn formats_a_unicode_path_with_spaces_preserving_crlf_and_permissions() {
    let directory = tempfile::tempdir().unwrap();
    let name = "样例 文件.do";
    let path = directory.path().join(name);
    let regression = "regress price mpg weight length headroom trunk turn displacement gear_ratio,";
    let source = format!("  gen  价格=x+1  \r\n{regression} vce(robust)\r\n");
    let expected = format!("gen 价格 = x + 1\r\n{regression} ///\r\n    vce(robust)\r\n");
    fs::write(&path, source.as_bytes()).unwrap();
    fs::write(directory.path().join("other.do"), source.as_bytes()).unwrap();

    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    #[cfg(unix)]
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();

    let formatted = run(directory.path(), &["fmt", name]);
    assert_eq!(formatted.status.code(), Some(0));
    assert_eq!(formatted.stdout, format!("Formatted {name}\n").as_bytes());
    assert!(formatted.stderr.is_empty());
    assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
    assert_eq!(
        fs::read(directory.path().join("other.do")).unwrap(),
        source.as_bytes()
    );
    #[cfg(unix)]
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o640
    );

    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(1_000_000_000))
        .unwrap();
    let modified = fs::metadata(&path).unwrap().modified().unwrap();
    for arguments in [&["fmt", name][..], &["fmt", "--dry-run", name]] {
        let clean = run(directory.path(), arguments);
        assert_eq!(clean.status.code(), Some(0));
        assert!(clean.stdout.is_empty());
        assert!(clean.stderr.is_empty());
        assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), modified);
    }
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 2);
}

#[test]
fn previews_a_read_only_file_with_either_flag_position() {
    let directory = tempfile::tempdir().unwrap();
    let name = "样例 文件.do";
    let path = directory.path().join(name);
    let source = "display 1\r\n  gen  x=y+1";
    let mut file = fs::File::create(&path).unwrap();
    file.write_all(source.as_bytes()).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(1_000_000_000))
        .unwrap();
    let metadata = file.metadata().unwrap();
    let modified = metadata.modified().unwrap();
    let permissions = metadata.permissions();
    let mut readonly = permissions.clone();
    readonly.set_readonly(true);
    file.set_permissions(readonly.clone()).unwrap();
    drop(file);

    let expected = format!(
        "--- {name}\n+++ {name}\n@@ -1,2 +1,2 @@\n display 1\r\n-  gen  x=y+1\n\\ No newline at end of file\n+gen x = y + 1\n\\ No newline at end of file\n"
    );
    for arguments in [["fmt", "--dry-run", name], ["fmt", name, "--dry-run"]] {
        let preview = run(directory.path(), &arguments);
        assert_eq!(preview.status.code(), Some(0));
        assert_eq!(String::from_utf8(preview.stdout).unwrap(), expected);
        assert!(preview.stderr.is_empty());
        assert_eq!(fs::read(&path).unwrap(), source.as_bytes());
        let metadata = fs::metadata(&path).unwrap();
        assert_eq!(metadata.modified().unwrap(), modified);
        assert_eq!(metadata.permissions(), readonly);
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }
    fs::set_permissions(&path, permissions).unwrap();
}

#[test]
fn reports_remaining_warnings_and_line_length_at_formatted_positions() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("sample.do");
    let text = "x".repeat(100);
    let source = format!("  gen  x=runiform()  \r\n  keep  if x>2  \r\n  di   \"{text}\"  \r\n");
    let expected = format!("gen x = runiform()\r\nkeep if x > 2\r\ndi \"{text}\"\r\n");
    fs::write(&path, &source).unwrap();

    let preview = run(directory.path(), &["fmt", "--dry-run", "sample.do"]);
    assert_eq!(preview.status.code(), Some(0));
    assert_eq!(fs::read(&path).unwrap(), source.as_bytes());
    let output = run(directory.path(), &["fmt", "sample.do"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"Formatted sample.do\n");
    assert_eq!(preview.stderr, output.stderr);
    let diagnostics = String::from_utf8(output.stderr).unwrap();
    assert!(
        diagnostics.contains("sample.do:1:9: warning[ST021]"),
        "{diagnostics}"
    );
    assert!(
        diagnostics.contains("sample.do:2:11: warning[ST020]"),
        "{diagnostics}"
    );
    assert!(
        diagnostics.contains("sample.do:3:81: style[ST024]: Line too long"),
        "{diagnostics}"
    );
    assert_eq!(fs::read(&path).unwrap(), expected.as_bytes());
}

#[test]
fn refuses_to_write_files_with_syntax_errors() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("broken.do");
    let source = b"  gen  price=x+1  \r\n  gen x=\"unterminated\r\n";
    fs::write(&path, source).unwrap();

    for arguments in [
        &["fmt", "broken.do"][..],
        &["fmt", "--dry-run", "broken.do"],
    ] {
        let output = run(directory.path(), arguments);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        let diagnostics = String::from_utf8(output.stderr).unwrap();
        assert!(diagnostics.contains("Cannot format Stata source with syntax errors"));
        assert!(diagnostics.contains("broken.do:2:9: error[ST001]: Unterminated string literal"));
        assert_eq!(fs::read(&path).unwrap(), source);
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}

#[test]
fn rejects_missing_paths_and_invalid_utf8() {
    let directory = tempfile::tempdir().unwrap();
    let invalid = directory.path().join("invalid.do");
    let contents = b"gen x = \xff\n";
    fs::write(&invalid, contents).unwrap();

    for (path, error) in [("missing.do", "missing.do"), ("invalid.do", "UTF-8")] {
        let output = run(directory.path(), &["fmt", path]);
        assert_eq!(output.status.code(), Some(1), "{path}");
        assert!(output.stdout.is_empty(), "{path}");
        let diagnostics = String::from_utf8(output.stderr).unwrap();
        assert!(diagnostics.starts_with("error: "), "{diagnostics}");
        assert!(diagnostics.contains(error), "{diagnostics}");
    }
    assert_eq!(fs::read(&invalid).unwrap(), contents);
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
fn leaves_a_read_only_file_intact_when_an_edit_is_required() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("readonly.do");
    let source = b"  gen  x=y+1\n";
    fs::write(&path, source).unwrap();
    let permissions = fs::metadata(&path).unwrap().permissions();
    let mut readonly = permissions.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&path, readonly).unwrap();

    let output = run(directory.path(), &["fmt", "readonly.do"]);
    fs::set_permissions(&path, permissions).unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("File is read-only")
    );
    assert_eq!(fs::read(&path).unwrap(), source);
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
fn formats_the_current_directory_by_default() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    fs::create_dir(root.join("nested")).unwrap();
    let paths = [
        Path::new(".").join("nested").join("child.do"),
        Path::new(".").join("root.do"),
    ];
    for path in &paths {
        fs::write(root.join(path), b"  gen  x=1\n").unwrap();
    }

    let output = run(root, &["fmt"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let expected = format!(
        "Formatted {}\nFormatted {}\n",
        paths[0].display(),
        paths[1].display()
    );
    assert_eq!(output.stdout, expected.as_bytes());
    for path in &paths {
        assert_eq!(fs::read(root.join(path)).unwrap(), b"gen x = 1\n");
    }

    for arguments in [&["fmt"][..], &["fmt", "."], &["fmt", "--dry-run"]] {
        let clean = run(root, arguments);
        assert_eq!(clean.status.code(), Some(0));
        assert!(clean.stdout.is_empty());
        assert!(clean.stderr.is_empty());
    }
}

#[test]
fn discovers_only_visible_do_files_in_write_and_preview_modes() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let scope = Path::new("project dir");
    let nested = scope.join("nested.do");
    let hidden_scope = scope.join(".sss");
    fs::create_dir_all(root.join(nested.join("deeper"))).unwrap();
    fs::create_dir_all(root.join(nested.join(".git"))).unwrap();
    fs::create_dir_all(root.join(scope.join(".git"))).unwrap();
    fs::create_dir_all(root.join(hidden_scope.join("inner"))).unwrap();
    fs::create_dir_all(root.join(nested.join("deeper").join(".sss"))).unwrap();

    let changed = [
        nested.join("deeper").join("child.do"),
        nested.join("mixed.dO"),
        scope.join("root.Do"),
        scope.join("uppercase.DO"),
    ];
    let ignored = [
        scope.join(".git").join("metadata.do"),
        nested.join(".git").join("metadata.do"),
        scope.join(".sss.do"),
        nested.join("deeper").join(".hidden.DO"),
        hidden_scope.join("inner").join("hidden-child.DO"),
        nested.join("deeper").join(".sss").join("hidden-child.Do"),
        scope.join("script.ado"),
        nested.join("backup.do.bak"),
        scope.join("notes.txt"),
        "sibling.do".into(),
    ];
    let source = b"  gen  x=1\n";
    for path in changed.iter().chain(&ignored) {
        fs::write(root.join(path), source).unwrap();
    }

    let preview = run(root, &["fmt", "project dir", "--dry-run"]);
    assert_eq!(preview.status.code(), Some(0));
    assert!(preview.stderr.is_empty());
    let expected: String = changed
        .iter()
        .map(|path| {
            format!(
                "--- {path}\n+++ {path}\n@@ -1 +1 @@\n-  gen  x=1\n+gen x = 1\n",
                path = path.display()
            )
        })
        .collect();
    assert_eq!(String::from_utf8(preview.stdout).unwrap(), expected);
    for path in changed.iter().chain(&ignored) {
        assert_eq!(fs::read(root.join(path)).unwrap(), source);
    }

    let output = run(root, &["fmt", "project dir"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let expected: String = changed
        .iter()
        .map(|path| format!("Formatted {}\n", path.display()))
        .collect();
    assert_eq!(output.stdout, expected.as_bytes());
    for path in changed {
        assert_eq!(fs::read(root.join(path)).unwrap(), b"gen x = 1\n");
    }
    for path in ignored {
        assert_eq!(fs::read(root.join(path)).unwrap(), source);
    }

    for path in [scope.join("notes.txt"), scope.join(".sss.do")] {
        let output = run(root, &[OsStr::new("fmt"), path.as_os_str()]);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(fs::read(root.join(path)).unwrap(), b"gen x = 1\n");
    }

    let output = run(root, &[OsStr::new("fmt"), hidden_scope.as_os_str()]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        fs::read(root.join(hidden_scope.join("inner").join("hidden-child.DO"))).unwrap(),
        b"gen x = 1\n"
    );
}

#[test]
fn succeeds_quietly_for_an_empty_directory() {
    let directory = tempfile::tempdir().unwrap();
    for arguments in [&["fmt"][..], &["fmt", "."], &["fmt", "--dry-run"]] {
        let output = run(directory.path(), arguments);
        assert_eq!(output.status.code(), Some(0));
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn leaves_git_metadata_alone_even_when_the_directory_is_selected() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let git = root.join(".git");
    fs::create_dir(&git).unwrap();
    let source = b"  gen  x=1\n";
    fs::write(git.join("metadata.do"), source).unwrap();

    for (current_dir, arguments) in [(root, &["fmt", ".git"][..]), (git.as_path(), &["fmt"])] {
        let output = run(current_dir, arguments);
        assert_eq!(output.status.code(), Some(0));
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
        assert_eq!(fs::read(git.join("metadata.do")).unwrap(), source);
    }
}

#[cfg(unix)]
#[test]
fn keeps_native_paths_for_arguments_and_discovered_files() {
    use std::os::unix::ffi::OsStrExt;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let scope = OsStr::from_bytes(b"scope-\xff");
    let file = OsStr::from_bytes(b"file-\xfe.do");
    let arguments = [OsStr::new("fmt"), scope];

    let missing = run(root, &arguments);
    assert_eq!(missing.status.code(), Some(1));
    let diagnostic = String::from_utf8(missing.stderr).unwrap();
    assert!(
        diagnostic.starts_with("error: scope-\u{fffd}: "),
        "{diagnostic}"
    );

    let created = fs::create_dir(root.join(scope));
    // macOS filesystems can reject non-UTF-8 names with EILSEQ.
    if cfg!(target_os = "macos")
        && created
            .as_ref()
            .is_err_and(|error| error.raw_os_error() == Some(92))
    {
        return;
    }
    created.unwrap();
    let path = root.join(scope).join(file);
    fs::write(&path, b"  gen  x=1\n").unwrap();

    let output = run(root, &arguments);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    assert_eq!(fs::read(path).unwrap(), b"gen x = 1\n");
}

#[cfg(unix)]
#[test]
fn skips_discovered_file_and_directory_links() {
    use std::os::unix::fs::symlink;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let scope = root.join("project");
    fs::create_dir(&scope).unwrap();
    let external = root.join("external.do");
    let source = b"  gen  x=1\n";
    fs::write(&external, source).unwrap();
    fs::write(scope.join("root.do"), source).unwrap();
    symlink(&external, scope.join("linked.do")).unwrap();
    symlink(root, scope.join("linked-directory")).unwrap();
    symlink(root.join("missing"), scope.join("broken.do")).unwrap();

    let output = run(root, &["fmt", "project"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"Formatted project/root.do\n");
    assert!(output.stderr.is_empty());
    assert_eq!(fs::read(&external).unwrap(), source);
    assert_eq!(fs::read(scope.join("root.do")).unwrap(), b"gen x = 1\n");

    let output = run(root, &["fmt", "project/linked.do"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(fs::read(&external).unwrap(), b"gen x = 1\n");
    assert!(
        fs::symlink_metadata(scope.join("linked.do"))
            .unwrap()
            .is_symlink()
    );
}

#[test]
fn reports_failed_files_and_continues_in_write_and_preview_modes() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let broken = b"  gen x=\"unterminated\n";
    let invalid = b"gen x = \xff\n";
    let draft = b"  gen  x=1\n";
    fs::write(root.join("a-broken.do"), broken).unwrap();
    fs::write(root.join("b-invalid.do"), invalid).unwrap();
    fs::write(root.join("z-valid.do"), draft).unwrap();

    let preview = run(root, &["fmt", "--dry-run"]);
    assert_eq!(fs::read(root.join("z-valid.do")).unwrap(), draft);
    let output = run(root, &["fmt"]);
    for result in [&preview, &output] {
        assert_eq!(result.status.code(), Some(1));
        let diagnostics = std::str::from_utf8(&result.stderr).unwrap();
        assert!(
            diagnostics.contains("a-broken.do:1:9: error[ST001]"),
            "{diagnostics}"
        );
        assert!(
            diagnostics.contains("b-invalid.do") && diagnostics.contains("UTF-8"),
            "{diagnostics}"
        );
    }
    assert!(
        String::from_utf8(preview.stdout)
            .unwrap()
            .contains("z-valid.do")
    );
    assert_eq!(
        output.stdout,
        format!(
            "Formatted {}\n",
            Path::new(".").join("z-valid.do").display()
        )
        .as_bytes()
    );
    assert_eq!(fs::read(root.join("a-broken.do")).unwrap(), broken);
    assert_eq!(fs::read(root.join("b-invalid.do")).unwrap(), invalid);
    assert_eq!(fs::read(root.join("z-valid.do")).unwrap(), b"gen x = 1\n");
}

#[cfg(unix)]
#[test]
fn reports_an_unreadable_directory_and_continues_with_other_files() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let unreadable = root.join("a-unreadable");
    fs::create_dir(&unreadable).unwrap();
    fs::write(root.join("z-valid.do"), b"  gen  x=1\n").unwrap();
    let original_permissions = fs::metadata(&unreadable).unwrap().permissions();
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).unwrap();
    let access = fs::read_dir(&unreadable);
    let output = run(root, &["fmt"]);
    fs::set_permissions(&unreadable, original_permissions).unwrap();

    if access.is_err() {
        assert_eq!(output.status.code(), Some(1));
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("a-unreadable")
        );
    }
    assert_eq!(fs::read(root.join("z-valid.do")).unwrap(), b"gen x = 1\n");
}

#[test]
fn previews_only_changed_files_in_order_and_keeps_the_directory_untouched() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let scope = Path::new("project");
    fs::create_dir_all(root.join(scope.join("nested"))).unwrap();
    let paths = [
        scope.join("a.do"),
        scope.join("nested").join("z.do"),
        scope.join("clean.do"),
    ];
    let contents: [&[u8]; 3] = [b"  gen  x=1\n", b"  gen  y=2\n", b"gen z = 3\n"];
    let timestamp = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    for (path, source) in paths.iter().zip(contents) {
        fs::write(root.join(path), source).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(root.join(path))
            .unwrap()
            .set_modified(timestamp)
            .unwrap();
    }

    for arguments in [
        ["fmt", "project", "--dry-run"],
        ["fmt", "--dry-run", "project"],
    ] {
        let output = run(root, &arguments);
        assert_eq!(output.status.code(), Some(0));
        assert!(output.stderr.is_empty());
        let expected = format!(
            "--- {a}\n+++ {a}\n@@ -1 +1 @@\n-  gen  x=1\n+gen x = 1\n--- {z}\n+++ {z}\n@@ -1 +1 @@\n-  gen  y=2\n+gen y = 2\n",
            a = paths[0].display(),
            z = paths[1].display()
        );
        assert_eq!(output.stdout, expected.as_bytes());
        for (path, source) in paths.iter().zip(contents) {
            assert_eq!(fs::read(root.join(path)).unwrap(), source);
            assert_eq!(
                fs::metadata(root.join(path)).unwrap().modified().unwrap(),
                timestamp
            );
        }
        assert_eq!(fs::read_dir(root.join(scope)).unwrap().count(), 3);
        assert_eq!(
            fs::read_dir(root.join(scope.join("nested")))
                .unwrap()
                .count(),
            1
        );
    }
}
