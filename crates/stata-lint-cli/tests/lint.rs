use std::{
    fs,
    path::Path,
    process::{Command, Output},
    time::{Duration, UNIX_EPOCH},
};

fn command(directory: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_stata-linter"));
    command.current_dir(directory).arg("lint").args(arguments);
    command
}

fn run(directory: &Path, arguments: &[&str]) -> Output {
    command(directory, arguments)
        .output()
        .expect("failed to run stata-linter lint")
}

#[test]
fn help_documents_the_optional_path_and_analysis_rules() {
    let directory = tempfile::tempdir().unwrap();
    let output = run(directory.path(), &["--help"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("Check Stata files without modifying them"));
    assert!(help.contains("Usage: stata-linter lint [OPTIONS] [PATH]"));
    assert!(help.contains("--analysis"));
    assert!(help.contains("ST020–ST022"));
    assert!(help.contains("case-insensitive"));
    assert!(help.contains("names starting with a dot"));
    assert!(help.contains("[default: .]"));
}

#[test]
fn both_modes_are_quiet_for_clean_files_and_batches() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let empty = run(root, &[]);
    assert_eq!(empty.status.code(), Some(0));
    assert!(empty.stdout.is_empty());
    assert!(empty.stderr.is_empty());

    fs::write(root.join("clean.do"), b"display 1\n").unwrap();
    for arguments in [
        &[][..],
        &["--analysis"],
        &["clean.do"],
        &["clean.do", "--analysis"],
    ] {
        let output = run(root, arguments);
        assert_eq!(output.status.code(), Some(0), "{arguments:?}");
        assert!(output.stdout.is_empty(), "{arguments:?}");
        assert!(output.stderr.is_empty(), "{arguments:?}");
    }
}

#[test]
fn analysis_reports_all_three_opt_in_rules_for_files_and_batches() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let source = concat!(
        "keep if 收入 > 0\r\n",
        "gen 随机 = runiform()\r\n",
        "display \"价格 `单位'\"\r\n",
        "local 单位 1\r\n",
    );
    fs::write(root.join("analysis.do"), source).unwrap();

    for arguments in [&[][..], &["analysis.do"]] {
        let output = run(root, arguments);
        assert_eq!(output.status.code(), Some(0));
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
    }

    let default_path = Path::new(".").join("analysis.do");
    for (arguments, path) in [
        (&["--analysis", "analysis.do"][..], "analysis.do"),
        (&["analysis.do", "--analysis"], "analysis.do"),
        (&["--analysis"], default_path.to_str().unwrap()),
    ] {
        let output = run(root, arguments);
        assert_eq!(output.status.code(), Some(1), "{arguments:?}");
        assert!(output.stderr.is_empty());
        let diagnostics = String::from_utf8(output.stdout).unwrap();
        let lines: Vec<_> = diagnostics.lines().collect();
        assert_eq!(lines.len(), 3, "{diagnostics}");
        for (line, expected) in lines.iter().zip([
            ":1:12: warning[ST020]: Numeric missing values pass this comparison.",
            ":2:10: warning[ST021]: Random results may not be reproducible.",
            ":3:13: warning[ST022]: Local macro is referenced before its first definition",
        ]) {
            assert!(line.starts_with(&format!("{path}{expected}")), "{line}");
        }
    }
}

#[test]
fn reports_syntax_style_and_marker_findings_without_touching_a_read_only_file() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let name = "样例 文件.do";
    let path = root.join(name);
    let source = format!(
        "gen 中 = \"unterminated\r\ngen x=1  \r\n// fmt: on\r\n// {}\r\n",
        "x".repeat(78)
    );
    fs::write(&path, &source).unwrap();
    let modified = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(modified)
        .unwrap();
    let mut permissions = fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&path, permissions.clone()).unwrap();

    let output = run(root, &[name]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    let diagnostics = String::from_utf8(output.stdout).unwrap();
    let lines: Vec<_> = diagnostics.lines().collect();
    assert_eq!(lines.len(), 6, "{diagnostics}");
    for (line, expected) in lines.iter().zip([
        ":1:9: error[ST001]: Unterminated string literal",
        ":2:6: style[ST017]: Use one space before the operator",
        ":2:7: style[ST017]: Use one space after the operator",
        ":2:8: style[ST018]: Remove trailing whitespace",
        ":3:1: warning[ST023]: Missing '// fmt: off' before '// fmt: on'",
        ":4:81: style[ST024]: Line too long (81 columns, limit 80, 1 over)",
    ]) {
        assert_eq!(*line, format!("{name}{expected}"));
    }
    assert_eq!(fs::read(&path).unwrap(), source.as_bytes());
    let metadata = fs::metadata(&path).unwrap();
    assert_eq!(metadata.permissions(), permissions);
    assert_eq!(metadata.modified().unwrap(), modified);
    assert_eq!(fs::read_dir(root).unwrap().count(), 1);
}

#[test]
fn directory_scans_are_recursive_and_ordered_and_allow_explicit_file_overrides() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    for folder in ["project/.git", "project/.hidden", "project/nested"] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    let selected = ["project/a.Do", "project/nested/b.DO"];
    let ignored = [
        "project/.git/config.do",
        "project/.hidden/child.do",
        "project/.hidden.do",
        "project/backup.do.bak",
        "project/script.ado",
        "outside.do",
    ];
    let source = b"gen x = 1  \n";
    for path in selected.iter().chain(&ignored) {
        fs::write(root.join(path), source).unwrap();
    }

    let output = run(root, &["project"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr.is_empty());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        [
            Path::new("project").join("a.Do"),
            Path::new("project").join("nested").join("b.DO"),
        ]
        .map(trailing_whitespace_diagnostic)
        .concat(),
    );

    for path in ["project/.hidden.do", "project/script.ado"] {
        let output = run(root, &[path]);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stderr.is_empty());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            trailing_whitespace_diagnostic(path),
        );
    }
    for path in selected.iter().chain(&ignored) {
        assert_eq!(fs::read(root.join(path)).unwrap(), source);
    }
}

#[test]
fn read_errors_take_precedence_over_findings_and_the_batch_continues() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let invalid = b"gen x = \xff\n";
    let draft = b"gen x = 1  \n";
    fs::write(root.join("a-finding.do"), draft).unwrap();
    fs::write(root.join("b-invalid.do"), invalid).unwrap();
    fs::write(root.join("z-finding.do"), draft).unwrap();

    let output = run(root, &[]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        ["a-finding.do", "z-finding.do"]
            .map(|path| Path::new(".").join(path))
            .map(trailing_whitespace_diagnostic)
            .concat(),
    );
    let stderr = String::from_utf8(output.stderr).unwrap();
    let invalid_path = Path::new(".").join("b-invalid.do");
    assert!(
        stderr.starts_with(&format!("error: {}: ", invalid_path.display())),
        "{stderr}"
    );
    assert!(stderr.contains("UTF-8"), "{stderr}");
    assert_eq!(fs::read(root.join("a-finding.do")).unwrap(), draft);
    assert_eq!(fs::read(root.join("b-invalid.do")).unwrap(), invalid);
    assert_eq!(fs::read(root.join("z-finding.do")).unwrap(), draft);
}

#[test]
fn missing_targets_report_operational_errors() {
    let directory = tempfile::tempdir().unwrap();
    let output = run(directory.path(), &["missing.do"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("error: missing.do: "), "{stderr}");
}

#[cfg(unix)]
#[test]
fn discovery_errors_take_precedence_and_leave_other_targets_checkable() {
    use std::os::unix::fs::PermissionsExt;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let unreadable = root.join("a-unreadable");
    fs::create_dir(&unreadable).unwrap();
    fs::write(root.join("z-finding.do"), b"gen x = 1  \n").unwrap();
    let permissions = fs::metadata(&unreadable).unwrap().permissions();
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).unwrap();
    let can_read = fs::read_dir(&unreadable).is_ok();
    let output = run(root, &[]);
    fs::set_permissions(&unreadable, permissions).unwrap();

    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        trailing_whitespace_diagnostic("./z-finding.do"),
    );
    if can_read {
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stderr.is_empty());
    } else {
        assert_eq!(output.status.code(), Some(2));
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.starts_with("error: ./a-unreadable: "), "{stderr}");
    }
}

#[cfg(unix)]
#[test]
fn rejects_a_nonregular_file_before_reading() {
    use std::os::unix::net::UnixListener;

    let directory = tempfile::Builder::new()
        .prefix("stata-lint-")
        .tempdir_in("/tmp")
        .unwrap();
    let root = directory.path();
    let _listener = UnixListener::bind(root.join("socket.do")).unwrap();

    let output = run(root, &["socket.do"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        output.stderr,
        b"error: socket.do: Expected a regular file\n",
    );
}

#[cfg(unix)]
#[test]
fn output_errors_take_precedence_over_findings() {
    use std::{os::fd::OwnedFd, os::unix::net::UnixStream};

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let path = root.join("findings.do");
    let source = b"gen x = 1  \n";
    fs::write(&path, source).unwrap();

    let (peer, stdout) = UnixStream::pair().unwrap();
    drop(peer);
    let output = command(root, &["findings.do"])
        .stdout(OwnedFd::from(stdout))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("error: findings.do: "), "{stderr}");
    assert_eq!(fs::read(&path).unwrap(), source);
}

fn trailing_whitespace_diagnostic(path: impl AsRef<Path>) -> String {
    format!(
        "{}:1:10: style[ST018]: Remove trailing whitespace\n",
        path.as_ref().display(),
    )
}
