//! Reads a source from a folder. The core does no input or output, so the files are read here.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use housemartin_core::{Source, SourceError};

/// Why no source was read from a folder.
///
/// The text of a message is for people and may change. [`FolderError::kind`] is the error's stable
/// name.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum FolderError {
    /// The folder that was given cannot be listed.
    #[error(
        "could not read the folder `{}`; give the path of the folder that holds the migration files, absolute or relative to the folder that the program runs in, and make sure that the program may read it: {error}",
        .path.display()
    )]
    FolderNotRead {
        /// The path as it was given.
        path: PathBuf,
        /// What the operating system answered.
        error: io::Error,
    },
    /// A file or a folder below the folder that was given cannot be read.
    #[error(
        "could not read `{}`; make sure that the program may read every file and every folder in the source folder, or move this one out of it: {error}",
        .path.display()
    )]
    EntryNotRead {
        /// The path of the entry.
        path: PathBuf,
        /// What the operating system answered.
        error: io::Error,
    },
    /// An entry is neither a file nor a folder. A symbolic link inside the folder is such an entry.
    #[error(
        "`{}` is neither a file nor a folder, and a symbolic link inside the folder is such an entry; put the file itself in the folder in place of a link, and move anything else out of the source folder",
        .path.display()
    )]
    NeitherFileNorFolder {
        /// The path of the entry.
        path: PathBuf,
    },
    /// The name of an entry is not valid UTF-8.
    #[error(
        "the name of `{}` is not valid UTF-8; rename it, or move it out of the source folder",
        .path.display()
    )]
    NameNotUtf8 {
        /// The path of the entry.
        path: PathBuf,
    },
    /// The core refuses the source.
    #[error(transparent)]
    Source(#[from] SourceError),
}

impl FolderError {
    /// The error's stable kind name. An error of the core has the kind that the core gives it.
    #[must_use]
    pub fn kind(&self) -> &'static str {
        match self {
            Self::FolderNotRead { .. } => "folder-not-read",
            Self::EntryNotRead { .. } => "entry-not-read",
            Self::NeitherFileNorFolder { .. } => "neither-file-nor-folder",
            Self::NameNotUtf8 { .. } => "name-not-utf8",
            Self::Source(error) => error.kind(),
        }
    }
}

/// Reads a source from a folder: every file of the folder and of its subfolders, at any depth, with
/// its bytes unchanged.
///
/// The path is used as given, relative to the folder that the program runs in or absolute. There is
/// no search for a folder and no default name.
///
/// # Errors
/// Every file is read before the source is checked, so an error of reading comes before every error
/// of the source. When more than one entry cannot be taken, the error names one of them.
///
/// - [`FolderError::FolderNotRead`] if the folder cannot be listed, for example because it does not
///   exist or is a file.
/// - [`FolderError::EntryNotRead`] if a file or a folder below it cannot be read.
/// - [`FolderError::NeitherFileNorFolder`] for an entry that is neither, such as a symbolic link
///   inside the folder.
/// - [`FolderError::NameNotUtf8`] for an entry whose name is not valid UTF-8.
/// - [`FolderError::Source`] if the files do not make a source.
pub fn read_folder(folder: impl AsRef<Path>) -> Result<Source, FolderError> {
    let folder = folder.as_ref();
    let folder_not_read = |error| FolderError::FolderNotRead {
        path: folder.to_path_buf(),
        error,
    };
    let listing = fs::read_dir(folder).map_err(folder_not_read)?;
    let mut files = BTreeMap::new();
    for entry in listing {
        add_entry(&entry.map_err(folder_not_read)?, "", &mut files)?;
    }
    Ok(Source::read(files)?)
}

/// Adds a file to `files`, or every file below a folder. `prefix` is the path from the source
/// folder to the folder of the entry, with `/` after each name.
fn add_entry(
    entry: &fs::DirEntry,
    prefix: &str,
    files: &mut BTreeMap<String, Vec<u8>>,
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
        files.insert(name, fs::read(&path).map_err(entry_not_read(&path))?);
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
