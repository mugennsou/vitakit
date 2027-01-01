//! Pictures that the app reads itself, such as from a database.

use std::sync::{Mutex, MutexGuard};

/// Gets the name of a picture, and returns its file.
type ReadPicture = dyn FnMut(&str) -> anyhow::Result<Option<Vec<u8>>> + Send;

struct Source {
    prefix: String,
    read: Box<ReadPicture>,
}

static SOURCES: Mutex<Vec<Source>> = Mutex::new(Vec::new());

/// Lets the app read all pictures itself whose address starts with a prefix. Has to be called in
/// `main`, before [`run_app`](crate::run_app).
///
/// ```ignore
/// nsh_platform_vita::provide_pictures("card:", move |name| database.read_picture(name));
///
/// image("card:46986414") // The name is 46986414.
/// ```
///
/// The code gets the address without the prefix, and returns the content of a JPEG or PNG file. If it
/// returns `None`, there is no such picture, and the view stays empty. An error is logged too. In both
/// cases, `on_error` of the view runs.
///
/// It runs in the thread that loads pictures, one at a time, so it may take a while.
pub fn provide_pictures(
    prefix: &str,
    read: impl FnMut(&str) -> anyhow::Result<Option<Vec<u8>>> + Send + 'static,
) {
    lock_sources().push(Source {
        prefix: prefix.to_string(),
        read: Box::new(read),
    });
}

/// Returns the file of a picture, or `None` if the app does not have it.
pub fn read(address: &str) -> anyhow::Result<Option<Vec<u8>>> {
    for source in lock_sources().iter_mut() {
        if let Some(name) = address.strip_prefix(&source.prefix) {
            return (source.read)(name);
        }
    }

    anyhow::bail!(
        "it is not from the assets of the app or from the web, and the app has not called \
         `provide_pictures` for it"
    )
}

fn lock_sources() -> MutexGuard<'static, Vec<Source>> {
    SOURCES.lock().expect("the app crashed in a picture source")
}
