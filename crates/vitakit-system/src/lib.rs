//! What an app can ask the system of the PlayStation Vita: who the app is, where it keeps its files
//! ([`app_folder`]), and what the user chose in the settings of the Vita, such as the language.

mod app;
mod settings;

pub use app::{app_folder, read_title_id};
pub use settings::{circle_confirms, read_language, read_setting, read_user_name};
