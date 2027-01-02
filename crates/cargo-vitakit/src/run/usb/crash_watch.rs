//! Notices when the app crashes. The system then saves a file about that in `ux0:data`.

use vita_link::{Entry, Vita, VitaPath};

const CRASH_FILE_FOLDER: &str = "ux0:data";
const CRASH_FILE_ENDING: &str = ".psp2dmp";

pub struct CrashWatch {
    /// The files of earlier crashes.
    old_files: Vec<Entry>,
    /// The file of this crash, as it was when we last looked.
    new_file: Option<Entry>,
}

impl CrashWatch {
    /// Has to be called before the app starts.
    pub fn start(vita: &mut impl Vita) -> anyhow::Result<Self> {
        Ok(Self {
            old_files: list_crash_files(vita)?,
            new_file: None,
        })
    }

    /// Returns the crash file if the app has crashed since the start. The system needs a moment to
    /// write it, so it is only complete when it has not grown since the last call.
    pub fn find_crash_file(&mut self, vita: &mut impl Vita) -> anyhow::Result<Option<VitaPath>> {
        let new_file = list_crash_files(vita)?
            .into_iter()
            .find(|file| self.old_files.iter().all(|old| old.name != file.name));

        let is_complete = new_file == self.new_file;
        self.new_file = new_file;

        match &self.new_file {
            Some(file) if is_complete => {
                let path = VitaPath::parse(&format!("{CRASH_FILE_FOLDER}/{}", file.name))?;

                Ok(Some(path))
            }
            _ => Ok(None),
        }
    }
}

fn list_crash_files(vita: &mut impl Vita) -> anyhow::Result<Vec<Entry>> {
    let mut files = vita.list(&VitaPath::parse(CRASH_FILE_FOLDER)?)?;
    files.retain(|file| file.name.ends_with(CRASH_FILE_ENDING));

    Ok(files)
}
