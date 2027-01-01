//! A file that is not complete yet.

use std::{fs, io, io::Read as _, path};

use anyhow::Context as _;
use sha2::Digest as _;

/// Two files beside the place of the complete one: `NAME.part` has the data so far, and
/// `NAME.part.source` says where they are from, so that a later download can go on.
pub struct PartialFile {
    complete_path: path::PathBuf,
    data_path: path::PathBuf,
    source_path: path::PathBuf,
}

/// What an earlier download left.
pub struct FileStart {
    pub size: u64,
    /// What the server called the version of the file.
    pub version: String,
}

impl PartialFile {
    pub fn new(complete_path: &path::Path) -> anyhow::Result<Self> {
        if let Some(directory) = complete_path.parent() {
            fs::create_dir_all(directory)
                .with_context(|| format!("{} cannot be created", directory.display()))?;
        }

        Ok(Self {
            complete_path: complete_path.into(),
            data_path: add_extension(complete_path, ".part"),
            source_path: add_extension(complete_path, ".part.source"),
        })
    }

    /// None if there is nothing from this address that a download could go on with.
    pub fn find_start(&self, url: &str) -> Option<FileStart> {
        let source = fs::read_to_string(&self.source_path).ok()?;
        let (source_url, version) = source.split_once('\n')?;
        let size = fs::metadata(&self.data_path).ok()?.len();

        (source_url == url && size > 0).then(|| FileStart {
            size,
            version: version.into(),
        })
    }

    /// Starts an empty file. Without a version, a later download cannot go on with it.
    pub fn create(&self, url: &str, version: Option<&str>) -> anyhow::Result<fs::File> {
        self.remove()?;
        let file = fs::File::create(&self.data_path)
            .with_context(|| format!("{} cannot be created", self.data_path.display()))?;
        if let Some(version) = version {
            fs::write(&self.source_path, format!("{url}\n{version}"))?;
        }

        Ok(file)
    }

    /// Opens the file to add to its end.
    pub fn append(&self) -> anyhow::Result<fs::File> {
        let file = fs::File::options().append(true).open(&self.data_path)?;

        Ok(file)
    }

    /// In hexadecimal.
    pub fn sha256(&self) -> anyhow::Result<String> {
        let mut file = fs::File::open(&self.data_path)?;
        let mut hash = sha2::Sha256::new();
        let mut part = vec![0; 64 * 1024];
        loop {
            let size = file.read(&mut part)?;
            if size == 0 {
                break;
            }
            hash.update(&part[..size]);
        }

        let digits = hash
            .finalize()
            .into_iter()
            .map(|byte| format!("{byte:02x}"));

        Ok(digits.collect())
    }

    /// Puts the complete file in its place.
    pub fn finish(&self) -> anyhow::Result<()> {
        // The Vita does not replace a file by giving its name to another.
        remove_if_there(&self.complete_path)?;
        fs::rename(&self.data_path, &self.complete_path)?;

        Ok(remove_if_there(&self.source_path)?)
    }

    pub fn remove(&self) -> anyhow::Result<()> {
        remove_if_there(&self.source_path)?;

        Ok(remove_if_there(&self.data_path)?)
    }
}

/// Unlike `with_extension`, this keeps the one that is there: `a.jpg` turns into `a.jpg.part`.
fn add_extension(path: &path::Path, extension: &str) -> path::PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(extension);

    name.into()
}

fn remove_if_there(path: &path::Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
