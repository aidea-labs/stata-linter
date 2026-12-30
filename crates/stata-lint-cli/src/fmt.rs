use std::{
    borrow::Cow,
    fs,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

use clap::{Arg, ArgAction, ArgMatches, Command};
use diffy::DiffOptions;
use stata_fmt::{FormatError, LintOptions};
use stata_lint::{Diagnostic, Severity};
use tempfile::NamedTempFile;

use crate::lint::{discover_targets, path_argument};

pub fn command() -> Command {
    Command::new("fmt")
        .about("Format Stata files in place")
        .arg(path_argument("File or directory to format. Directory scans find .do files recursively (case-insensitive) and skip names starting with a dot."))
        .arg(
            Arg::new("dry-run")
                .long("dry-run")
                .action(ArgAction::SetTrue)
                .help("Show formatting changes as unified diffs without writing files"),
        )
}

pub fn run(matches: &ArgMatches) -> ExitCode {
    let dry_run = matches.get_flag("dry-run");
    let targets = discover_targets(matches);
    let mut status = ExitCode::SUCCESS;
    for (path, error) in targets.errors {
        status = report_io_error(&path, error);
    }
    for file in targets.files {
        if format_one_file(&file, dry_run) != ExitCode::SUCCESS {
            status = ExitCode::FAILURE;
        }
    }
    status
}

fn format_one_file(path: &Path, dry_run: bool) -> ExitCode {
    match format_file(path, dry_run) {
        Ok(status) => status,
        Err(error) => report_io_error(path, error),
    }
}

fn report_io_error(path: &Path, error: io::Error) -> ExitCode {
    eprintln!("error: {}: {error}", path.display());
    ExitCode::FAILURE
}

fn format_file(path: &Path, dry_run: bool) -> io::Result<ExitCode> {
    // Resolve links so that replacing the file leaves a symbolic link intact.
    let target = fs::canonicalize(path)?;
    let metadata = fs::symlink_metadata(&target)?;
    if !metadata.is_file() {
        return Err(io::Error::other("Expected a regular file"));
    }
    let source = fs::read_to_string(&target)?;
    let options = LintOptions::default();
    let formatted = match stata_fmt::format_with_options(&source, &options) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("error: {}: {error}", path.display());
            if let FormatError::Syntax(diagnostics) = error {
                report_diagnostics(path, &source, diagnostics);
            }
            return Ok(ExitCode::FAILURE);
        }
    };

    if formatted != source {
        if dry_run {
            let filename = path.to_string_lossy().into_owned();
            let patch = DiffOptions::new()
                .set_original_filename(filename.clone())
                .set_modified_filename(filename)
                .create_patch(&source, &formatted);
            write!(io::stdout().lock(), "{patch}")?;
        } else {
            replace_file(&target, source.as_bytes(), formatted.as_bytes(), &metadata)?;
            println!("Formatted {}", path.display());
        }
    }

    let remaining = stata_lint::lint_with_options(&formatted, &options)
        .into_iter()
        .map(|finding| finding.diagnostic)
        .filter(|diagnostic| {
            diagnostic.severity == Severity::Warning || diagnostic.code == "ST024"
        });
    report_diagnostics(path, &formatted, remaining);
    Ok(ExitCode::SUCCESS)
}

fn replace_file(
    target: &Path,
    original: &[u8],
    formatted: &[u8],
    metadata: &fs::Metadata,
) -> io::Result<()> {
    // A rename only requires directory access. Respect file permissions as well.
    let permissions = metadata.permissions();
    if permissions.readonly() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "File is read-only",
        ));
    }
    fs::OpenOptions::new().write(true).open(target)?;

    let parent = target.parent().expect("a canonical file path has a parent");
    let mut temporary = NamedTempFile::new_in(parent)?;
    temporary.write_all(formatted)?;
    temporary.as_file().set_permissions(permissions.clone())?;
    temporary.as_file().sync_all()?;

    // Recheck the snapshot immediately before replacing the named file.
    let current = fs::symlink_metadata(target)?;
    if !current.is_file()
        || current.modified().ok() != metadata.modified().ok()
        || current.permissions() != permissions
        || fs::read(target)? != original
    {
        return Err(io::Error::other("File changed while formatting"));
    }
    temporary.persist(target).map_err(|error| error.error)?;
    Ok(())
}

fn report_diagnostics(
    path: &Path,
    source: &str,
    diagnostics: impl IntoIterator<Item = Diagnostic<Cow<'static, str>>>,
) {
    let (mut line, mut column) = (1, 1);
    let mut previous_offset = 0;
    for diagnostic in diagnostics {
        let mut chars = source[previous_offset..diagnostic.offset]
            .chars()
            .peekable();
        while let Some(character) = chars.next() {
            match character {
                '\r' | '\n' => {
                    if character == '\r' {
                        chars.next_if_eq(&'\n');
                    }
                    line += 1;
                    column = 1;
                }
                _ => column += 1,
            }
        }
        eprintln!(
            "{}:{line}:{column}: {}[{}]: {}",
            path.display(),
            diagnostic.severity,
            diagnostic.code,
            diagnostic.message
        );
        previous_offset = diagnostic.offset;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_target_is_not_overwritten_even_with_the_same_mtime() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("input.do");
        let original = b"  gen  x=1\n";
        fs::write(&path, original).unwrap();
        let metadata = fs::metadata(&path).unwrap();
        let modified = metadata.modified().unwrap();
        let external_edit = b"  gen  y=2\n";
        fs::write(&path, external_edit).unwrap();
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), modified);

        let error = replace_file(&path, original, b"gen x = 1\n", &metadata).unwrap_err();
        assert_eq!(error.to_string(), "File changed while formatting");
        assert_eq!(fs::read(&path).unwrap(), external_edit);
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}
