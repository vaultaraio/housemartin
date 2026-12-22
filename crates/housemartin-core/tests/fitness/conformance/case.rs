//! Reads the folders and the JSON files of the suite: the entries of a folder, the files or the
//! ledger of a case with its expected result, and one JSON file in the type that the caller asks for.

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

/// The files of a case, and the result its `expected.json` asks for.
pub(super) fn read_case<E: DeserializeOwned>(
    folder: &Path,
) -> Result<(BTreeMap<String, Vec<u8>>, E), Failure> {
    let mut files = BTreeMap::new();
    let mut expected = None;
    for entry in entries(folder)? {
        match (entry.name.as_str(), entry.is_folder) {
            ("expected.json", false) => expected = Some(read_json(&entry.path)?),
            ("source", true) => collect_files(&entry.path, "", &mut files)?,
            _ => {
                return Err(Failure::new(
                    &entry.path,
                    "a case holds only expected.json and the folder source",
                ));
            }
        }
    }
    let expected = expected.ok_or_else(|| Failure::new(folder, "the case has no expected.json"))?;
    Ok((files, expected))
}

/// The ledger of a case, and the result its `expected.json` asks for.
pub(super) fn read_ledger_case<L: DeserializeOwned, E: DeserializeOwned>(
    folder: &Path,
) -> Result<(L, E), Failure> {
    let mut ledger = None;
    let mut expected = None;
    for entry in entries(folder)? {
        match (entry.name.as_str(), entry.is_folder) {
            ("ledger.json", false) => ledger = Some(read_json(&entry.path)?),
            ("expected.json", false) => expected = Some(read_json(&entry.path)?),
            _ => {
                return Err(Failure::new(
                    &entry.path,
                    "a case holds only ledger.json and expected.json",
                ));
            }
        }
    }
    let ledger = ledger.ok_or_else(|| Failure::new(folder, "the case has no ledger.json"))?;
    let expected = expected.ok_or_else(|| Failure::new(folder, "the case has no expected.json"))?;
    Ok((ledger, expected))
}
