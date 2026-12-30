use std::{
    env, fs,
    path::PathBuf,
    process::{self, Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let path = env::temp_dir().join(format!(
            "stata-linter-test-{}-{}",
            process::id(),
            timestamp.as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn run(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_stata-linter"))
            .current_dir(&self.0)
            .args(arguments)
            .output()
            .expect("failed to run stata-linter")
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn help_lists_only_supported_options_and_is_the_default() {
    let directory = TestDirectory::new();
    let default = directory.run(&[]);
    assert_eq!(default.status.code(), Some(0));
    assert!(default.stderr.is_empty());
    assert_eq!(fs::read_dir(&directory.0).unwrap().count(), 0);

    let help = std::str::from_utf8(&default.stdout).expect("invalid UTF-8 on stdout");
    let (usage, help) = help.split_once("\nCommands:\n").expect("missing commands");
    let (commands, options) = help.split_once("\nOptions:\n").expect("missing options");
    assert_eq!(usage.trim(), "Usage: stata-linter [COMMAND]");
    let command_names: Vec<_> = commands
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .collect();
    assert_eq!(command_names, ["fmt", "help"]);
    let flags: Vec<_> = options
        .split_whitespace()
        .filter(|word| word.starts_with('-'))
        .collect();
    assert_eq!(flags, ["-h,", "--help", "-V,", "--version"]);

    for arguments in [["--help"], ["-h"]] {
        let output = directory.run(&arguments);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(output.stdout, default.stdout);
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn version_matches_the_cargo_package() {
    let directory = TestDirectory::new();
    for arguments in [["--version"], ["-V"]] {
        let output = directory.run(&arguments);
        assert_eq!(output.status.code(), Some(0));
        assert_eq!(
            output.stdout,
            concat!("stata-linter ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
        );
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn unsupported_arguments_fail_with_a_usage_error() {
    let directory = TestDirectory::new();
    let dofile = directory.0.join("dofile.do");
    let contents = b"display 1\n";
    fs::write(&dofile, contents).unwrap();

    for arguments in [
        &["dofile.do"][..],
        &["lint"],
        &["fmt", "dofile.do", "other.do"],
        &["fmt", "--diff", "dofile.do"],
        &["format"],
        &["format", "dofile.do"],
        &["--fix", "dofile.do"],
        &["--unknown"],
        &["--", "dofile.do"],
    ] {
        let output = directory.run(arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        assert!(output.stdout.is_empty(), "{arguments:?}");
        let stderr = String::from_utf8(output.stderr).expect("invalid UTF-8 on stderr");
        assert!(stderr.starts_with("error: "), "{stderr}");
        assert!(stderr.contains("Usage: stata-linter"), "{stderr}");
        assert_eq!(fs::read(&dofile).unwrap(), contents, "{arguments:?}");
        assert_eq!(
            fs::read_dir(&directory.0).unwrap().count(),
            1,
            "{arguments:?}"
        );
    }
}
