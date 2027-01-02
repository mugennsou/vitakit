//! What an app can ask the system of the PlayStation Vita: who the app is, where it keeps its files
//! ([`app_folder`]), and what the user chose in the settings of the Vita, such as the language.
//! It can also read the clock ([`read_local_time`]) and the battery ([`read_battery`]), and keep the
//! screen on ([`keep_screen_on`]).

mod app;
mod battery;
mod screen;
mod settings;
mod time;

pub use app::{app_folder, read_title_id};
pub use battery::{Battery, read_battery};
pub use screen::keep_screen_on;
pub use settings::{
    circle_confirms, read_language, read_setting, read_user_name, uses_24_hour_clock,
};
pub use time::{LocalTime, read_local_time};
