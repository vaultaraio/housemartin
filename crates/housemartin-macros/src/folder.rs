//! Reads the folder of a source when a program is compiled, and has the core check its files.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use housemartin_core::{Source, SourceError};

// SMELL: `read_folder` of the library `housemartin` has its own copy of this walk and of its four
// errors of reading. This crate cannot call it, because the library depends on this crate. Change a
// rule of reading a folder in both.

/// Why the macro takes no source from a folder. The message is the text of the compile error.
#[derive(Debug, thiserror::Error)]
pub(crate) enum FolderError {
    #[error(
        "the folder `{folder}` was given as a relative path, and the folder of the package's manifest is not known because `CARGO_MANIFEST_DIR` is not set or is not valid UTF-8; give an absolute path, or compile with Cargo"
    )]
    ManifestFolderUnknown { folder: String },
    #[error(
        "could not read the folder `{}`; give the path of the folder that holds the migration files, absolute or relative to the folder of the package's manifest, and make sure that the compiler may read it: {error}",
        .path.display()
    )]
    FolderNotRead { path: PathBuf, error: io::Error },
    #[error(
        "could not read `{}`; make sure that the compiler may read every file and every folder in the source folder, or move this one out of it: {error}",
        .path.display()
    )]
    EntryNotRead { path: PathBuf, error: io::Error },
    #[error(
        "`{}` is neither a file nor a folder, and a symbolic link inside the folder is such an entry; put the file itself in the folder in place of a link, and move anything else out of the source folder",
        .path.display()
    )]
    NeitherFileNorFolder { path: PathBuf },
    #[error(
        "the name of `{}` is not valid UTF-8; rename it, or move it out of the source folder",
        .path.display()
    )]
    NameNotUtf8 { path: PathBuf },
    #[error(transparent)]
    Source(#[from] SourceError),
}

pub(crate) struct SourceFile {
    pub(crate) bytes: Vec<u8>,
    /// Where the file is on the machine that compiles the program.
    pub(crate) path: String,
}

/// Reads every file of the folder and of its subfolders, by its name in the source, and checks
/// that the files make a source. A relative folder is taken from `manifest_folder`.
pub(crate) fn read(
    manifest_folder: Option<&str>,
    folder: &str,
) -> Result<BTreeMap<String, SourceFile>, FolderError> {
    let path = locate(manifest_folder, folder)?;
    let folder_not_read = |error| FolderError::FolderNotRead {
        path: path.clone(),
        error,
    };
    let listing = fs::read_dir(&path).map_err(folder_not_read)?;
    let mut files = BTreeMap::new();
    for entry in listing {
        add_entry(&entry.map_err(folder_not_read)?, "", &mut files)?;
    }
    let contents = files
        .iter()
        .map(|(name, file)| (name.clone(), file.bytes.clone()))
        .collect();
    Source::read(contents)?;
    Ok(files)
}

fn locate(manifest_folder: Option<&str>, folder: &str) -> Result<PathBuf, FolderError> {
    let given = Path::new(folder);
    if given.is_absolute() {
        return Ok(given.to_path_buf());
    }
    match manifest_folder {
        Some(manifest_folder) => Ok(Path::new(manifest_folder).join(given)),
        None => Err(FolderError::ManifestFolderUnknown {
            folder: folder.to_owned(),
        }),
    }
}

/// Adds a file to `files`, or every file below a folder. `prefix` is the path from the source
/// folder to the folder of the entry, with `/` after each name.
fn add_entry(
    entry: &fs::DirEntry,
    prefix: &str,
    files: &mut BTreeMap<String, SourceFile>,
) -> Result<(), FolderError> {
    let path = entry.path();
    let name = entry
        .file_name()
        .into_string()
        .map_err(|_| FolderError::NameNotUtf8 { path: path.clone() })?;
    let name = format!("{prefix}{name}");
    let file_type = entry.file_type().map_err(entry_not_read(&path))?;
    if file_type.is_dir() {
        let prefix = format!("{name}/");
        for inner in fs::read_dir(&path).map_err(entry_not_read(&path))? {
            add_entry(&inner.map_err(entry_not_read(&path))?, &prefix, files)?;
        }
    } else if file_type.is_file() {
        let bytes = fs::read(&path).map_err(entry_not_read(&path))?;
        // The path is valid UTF-8, so this changes nothing in it: the folder was given as UTF-8
        // text, and every name below it was checked.
        let path = path.to_string_lossy().into_owned();
        files.insert(name, SourceFile { bytes, path });
    } else {
        return Err(FolderError::NeitherFileNorFolder { path });
    }
    Ok(())
}

fn entry_not_read(path: &Path) -> impl FnOnce(io::Error) -> FolderError {
    move |error| FolderError::EntryNotRead {
        path: path.to_path_buf(),
        error,
    }
}
