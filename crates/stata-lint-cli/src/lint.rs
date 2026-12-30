use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

use clap::{Arg, ArgMatches, value_parser};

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
