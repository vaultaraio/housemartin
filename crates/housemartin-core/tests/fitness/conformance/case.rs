//! Reads the folders and the JSON files of the suite: the entries of a folder, the parts of a
//! case, and one JSON file in the type that the caller asks for.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

/// A part of the suite that is not as it should be, and where it is.
pub(super) struct Failure {
    place: String,
    problem: String,
}

impl Failure {
    pub(super) fn new(place: &Path, problem: impl fmt::Display) -> Self {
        Self {
            // The Debug form shows a name that is not UTF-8 exactly, and `display` does not.
            place: format!("{place:?}"),
            problem: problem.to_string(),
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.place, self.problem)
    }
}

pub(super) struct Entry {
    pub(super) name: String,
    pub(super) path: PathBuf,
    pub(super) is_folder: bool,
}

/// The entries of a folder in byte order of their names. A name that is not UTF-8 is a failure.
pub(super) fn entries(folder: &Path) -> Result<Vec<Entry>, Failure> {
    let listing = fs::read_dir(folder).map_err(|error| Failure::new(folder, error))?;
    let mut entries = Vec::new();
    for item in listing {
        let item = item.map_err(|error| Failure::new(folder, error))?;
        let path = item.path();
        let name = item
            .file_name()
            .into_string()
            .map_err(|_| Failure::new(&path, "the name is not UTF-8"))?;
        let kind = item
            .file_type()
            .map_err(|error| Failure::new(&path, error))?;
        if !kind.is_dir() && !kind.is_file() {
            return Err(Failure::new(&path, "it is neither a file nor a folder"));
        }
        entries.push(Entry {
            name,
            path,
            is_folder: kind.is_dir(),
        });
    }
    entries.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(entries)
}

/// Adds every file under `folder` to `files`, named by its path from the source with `/` between parts.
fn collect_files(
    folder: &Path,
    prefix: &str,
    files: &mut BTreeMap<String, Vec<u8>>,
) -> Result<(), Failure> {
    for entry in entries(folder)? {
        let name = format!("{prefix}{}", entry.name);
        if entry.is_folder {
            collect_files(&entry.path, &format!("{name}/"), files)?;
        } else {
            let bytes = fs::read(&entry.path).map_err(|error| Failure::new(&entry.path, error))?;
            files.insert(name, bytes);
        }
    }
    Ok(())
}

pub(super) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, Failure> {
    let bytes = fs::read(path).map_err(|error| Failure::new(path, error))?;
    serde_json::from_slice(&bytes).map_err(|error| Failure::new(path, error))
}

/// One case folder, once its entries are known to be ones that its kind of case may hold.
pub(super) struct Case {
    folder: PathBuf,
    /// The files under `source/`, if the case has that folder.
    pub(super) source: Option<BTreeMap<String, Vec<u8>>>,
}

impl Case {
    /// Reads the entries of a case folder. `parts` names what the case may hold, with `/` after
    /// the name of a folder.
    pub(super) fn open(folder: &Path, parts: &[&str]) -> Result<Self, Failure> {
        let mut source = None;
        for entry in entries(folder)? {
            let part = if entry.is_folder {
                format!("{}/", entry.name)
            } else {
                entry.name
            };
            if !parts.contains(&part.as_str()) {
                return Err(Failure::new(
                    &entry.path,
                    format!("a case here holds only {}", parts.join(", ")),
                ));
            }
            if part == "source/" {
                let mut files = BTreeMap::new();
                collect_files(&entry.path, "", &mut files)?;
                source = Some(files);
            }
        }
        Ok(Self {
            folder: folder.to_path_buf(),
            source,
        })
    }

    /// Reads a JSON file of the case into the type that the caller asks for.
    pub(super) fn json<T: DeserializeOwned>(&self, name: &str) -> Result<T, Failure> {
        let path = self.folder.join(name);
        if !path.is_file() {
            return Err(Failure::new(
                &self.folder,
                format!("the case has no {name}"),
            ));
        }
        read_json(&path)
    }
}
