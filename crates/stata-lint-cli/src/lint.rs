use std::{
    borrow::Cow,
    ffi::OsStr,
    fmt::Display,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use stata_lint::{Diagnostic, LintOptions};

pub fn command() -> Command {
    Command::new("lint")
        .about("Check Stata files without modifying them")
        .arg(path_argument("File or directory to check. Directory scans find .do files recursively (case-insensitive) and skip names starting with a dot."))
        .arg(
            Arg::new("analysis")
                .long("analysis")
                .action(ArgAction::SetTrue)
                .help("Also check for missing-value filters, random seeds, and local macro scope (ST020–ST022)"),
        )
}

pub fn run(matches: &ArgMatches) -> ExitCode {
    let mut options = LintOptions::default();
    if !matches.get_flag("analysis") {
        for code in ["ST020", "ST021", "ST022"] {
            options
                .ignore(code)
                .expect("analysis rules are implemented");
        }
    }

    let targets = discover_targets(matches);
    let mut failed = !targets.errors.is_empty();
    let mut found = false;
    let mut stdout = io::stdout().lock();
    for (path, error) in targets.errors {
        report_error(&path, error);
    }
    for path in targets.files {
        match lint_file(&path, &options, &mut stdout) {
            Ok(has_findings) => found |= has_findings,
            Err(error) => {
                failed = true;
                report_error(&path, error);
            }
        }
    }
    match (failed, found) {
        (true, _) => ExitCode::from(2),
        (false, true) => ExitCode::FAILURE,
        (false, false) => ExitCode::SUCCESS,
    }
}

fn report_error(path: &Path, error: io::Error) {
    let _ = writeln!(io::stderr().lock(), "error: {}: {error}", path.display());
}

fn lint_file(path: &Path, options: &LintOptions, writer: &mut impl Write) -> io::Result<bool> {
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::other("Expected a regular file"));
    }
    let source = fs::read_to_string(path)?;
    let mut diagnostics = check(&source, options).peekable();
    let found = diagnostics.peek().is_some();
    if found {
        write_diagnostics(writer, path, &source, diagnostics)?;
        writer.flush()?;
    }
    Ok(found)
}

#[derive(Default)]
pub struct Targets {
    pub files: Vec<PathBuf>,
    pub errors: Vec<(PathBuf, io::Error)>,
}

pub fn path_argument(help: &'static str) -> Arg {
    Arg::new("path")
        .value_name("PATH")
        .value_parser(value_parser!(PathBuf))
        .default_value(".")
        .help(help)
}

pub fn discover_targets(matches: &ArgMatches) -> Targets {
    let path = matches
        .get_one::<PathBuf>("path")
        .expect("the path argument has a default value");
    let mut targets = Targets::default();
    let result = match fs::metadata(path) {
        Ok(metadata) if metadata.is_dir() => discover_directory(path, &mut targets),
        Ok(_) => {
            targets.files.push(path.clone());
            Ok(())
        }
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        targets.errors.push((path.clone(), error));
    }
    targets
}

fn discover_directory(path: &Path, targets: &mut Targets) -> io::Result<()> {
    let target = fs::canonicalize(path)?;
    if path.file_name() == Some(OsStr::new(".git"))
        || target
            .components()
            .any(|component| component.as_os_str() == ".git")
    {
        return Ok(());
    }

    let mut directories = vec![path.to_path_buf()];
    while let Some(directory) = directories.pop() {
        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) => {
                targets.errors.push((directory, error));
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) if entry.file_name().as_encoded_bytes().starts_with(b".") => continue,
                Ok(entry) => entry,
                Err(error) => {
                    targets.errors.push((directory.clone(), error));
                    continue;
                }
            };
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => directories.push(path),
                Ok(kind)
                    if kind.is_file()
                        && path
                            .extension()
                            .is_some_and(|extension| extension.eq_ignore_ascii_case("do")) =>
                {
                    targets.files.push(path);
                }
                Ok(_) => {}
                Err(error) => targets.errors.push((path, error)),
            }
        }
    }

    targets.files.sort();
    targets
        .errors
        .sort_by(|(left_path, left_error), (right_path, right_error)| {
            (left_path, left_error.raw_os_error()).cmp(&(right_path, right_error.raw_os_error()))
        });
    Ok(())
}

pub fn check(
    source: &str,
    options: &LintOptions,
) -> impl Iterator<Item = Diagnostic<Cow<'static, str>>> {
    stata_lint::lint_with_options(source, options)
        .into_iter()
        .map(|finding| finding.diagnostic)
}

/// Write diagnostics whose byte offsets are in source order.
pub fn write_diagnostics<M: Display>(
    writer: &mut impl Write,
    path: &Path,
    source: &str,
    diagnostics: impl IntoIterator<Item = Diagnostic<M>>,
) -> io::Result<()> {
    let (mut line, mut column) = (1, 1);
    let mut previous_offset = 0;
    let mut previous_was_cr = false;
    for diagnostic in diagnostics {
        for character in source[previous_offset..diagnostic.offset].chars() {
            match character {
                '\n' if previous_was_cr => {}
                '\r' | '\n' => {
                    line += 1;
                    column = 1;
                }
                _ => column += 1,
            }
            previous_was_cr = character == '\r';
        }
        writeln!(
            writer,
            "{}:{line}:{column}: {}[{}]: {}",
            path.display(),
            diagnostic.severity,
            diagnostic.code,
            diagnostic.message
        )?;
        previous_offset = diagnostic.offset;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use stata_lint::Severity;

    #[test]
    fn writes_character_columns_across_mixed_line_endings() {
        let source = "αx\rβy\n中z\r\n后w";
        let diagnostics = [
            ('x', Severity::Error, "ST001", "First message"),
            ('y', Severity::Warning, "ST020", "Second message"),
            ('z', Severity::Style, "ST024", "Third message"),
            ('\n', Severity::Warning, "ST021", "Inside CRLF"),
            ('w', Severity::Warning, "ST020", "Fourth line"),
        ]
        .map(|(character, severity, code, message)| Diagnostic {
            severity,
            code,
            message,
            offset: source.rfind(character).unwrap(),
        });
        let mut output = Vec::new();
        write_diagnostics(&mut output, Path::new("样例 文件.do"), source, diagnostics).unwrap();
        assert_eq!(
            String::from_utf8(output).unwrap(),
            concat!(
                "样例 文件.do:1:2: error[ST001]: First message\n",
                "样例 文件.do:2:2: warning[ST020]: Second message\n",
                "样例 文件.do:3:2: style[ST024]: Third message\n",
                "样例 文件.do:4:1: warning[ST021]: Inside CRLF\n",
                "样例 文件.do:4:2: warning[ST020]: Fourth line\n",
            ),
        );
    }
}
