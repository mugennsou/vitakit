use std::{
    fs, io,
    path::{Component, Path, PathBuf},
};

use crate::{AmbientAuthority, time::SystemTime};

pub use std::fs::ReadDir;

pub struct File(fs::File);

impl File {
    pub fn into_std(self) -> fs::File {
        self.0
    }

    pub fn metadata(&self) -> io::Result<Metadata> {
        self.0.metadata().map(Metadata)
    }

    pub fn set_len(&self, len: u64) -> io::Result<()> {
        self.0.set_len(len)
    }
}

impl io::Read for File {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.0.read(buffer)
    }
}

impl io::Write for File {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

pub struct OpenOptions(fs::OpenOptions);

impl OpenOptions {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(fs::OpenOptions::new())
    }

    pub fn read(&mut self, on: bool) -> &mut Self {
        self.0.read(on);
        self
    }

    pub fn write(&mut self, on: bool) -> &mut Self {
        self.0.write(on);
        self
    }

    pub fn create(&mut self, on: bool) -> &mut Self {
        self.0.create(on);
        self
    }
}

pub struct DirBuilder(bool);

impl DirBuilder {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(false)
    }

    pub fn recursive(&mut self, on: bool) -> &mut Self {
        self.0 = on;
        self
    }
}

pub struct Metadata(fs::Metadata);

impl Metadata {
    pub fn len(&self) -> u64 {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn is_file(&self) -> bool {
        self.0.is_file()
    }

    pub fn is_dir(&self) -> bool {
        self.0.is_dir()
    }

    pub fn is_symlink(&self) -> bool {
        self.0.is_symlink()
    }

    pub fn permissions(&self) -> fs::Permissions {
        self.0.permissions()
    }

    pub fn accessed(&self) -> io::Result<SystemTime> {
        self.0.accessed().map(SystemTime)
    }

    pub fn created(&self) -> io::Result<SystemTime> {
        self.0.created().map(SystemTime)
    }

    pub fn modified(&self) -> io::Result<SystemTime> {
        self.0.modified().map(SystemTime)
    }
}

pub struct Dir(PathBuf);

impl Dir {
    pub fn open_ambient_dir(path: impl AsRef<Path>, _: AmbientAuthority) -> io::Result<Self> {
        let path = path.as_ref();
        if !fs::metadata(path)?.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }

        Ok(Self(path.to_owned()))
    }

    pub fn open_with(&self, path: impl AsRef<Path>, options: &OpenOptions) -> io::Result<File> {
        options.0.open(self.inside(path)?).map(File)
    }

    pub fn create_dir_with(&self, path: impl AsRef<Path>, builder: &DirBuilder) -> io::Result<()> {
        let path = self.inside(path)?;

        fs::DirBuilder::new().recursive(builder.0).create(path)
    }

    pub fn metadata(&self, path: impl AsRef<Path>) -> io::Result<Metadata> {
        fs::metadata(self.inside(path)?).map(Metadata)
    }

    pub fn symlink_metadata(&self, path: impl AsRef<Path>) -> io::Result<Metadata> {
        self.metadata(path)
    }

    pub fn read_link_contents(&self, path: impl AsRef<Path>) -> io::Result<PathBuf> {
        self.metadata(path)?;

        // What POSIX answers for something that is not a link.
        Err(io::ErrorKind::InvalidInput.into())
    }

    pub fn read_dir(&self, path: impl AsRef<Path>) -> io::Result<ReadDir> {
        fs::read_dir(self.inside(path)?)
    }

    pub fn remove_file(&self, path: impl AsRef<Path>) -> io::Result<()> {
        fs::remove_file(self.inside(path)?)
    }

    pub fn remove_dir(&self, path: impl AsRef<Path>) -> io::Result<()> {
        fs::remove_dir(self.inside(path)?)
    }

    pub fn rename(
        &self,
        from: impl AsRef<Path>,
        to_dir: &Self,
        to: impl AsRef<Path>,
    ) -> io::Result<()> {
        fs::rename(self.inside(from)?, to_dir.inside(to)?)
    }

    fn inside(&self, path: impl AsRef<Path>) -> io::Result<PathBuf> {
        let path = path.as_ref();
        let stays = path
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
        // `ux0:data` has a device in it and is absolute, though Rust does not know it.
        if !stays || path.as_os_str().as_encoded_bytes().contains(&b':') {
            return Err(io::ErrorKind::PermissionDenied.into());
        }

        Ok(self.0.join(path))
    }
}
