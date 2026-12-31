//! NSH has zstd for signed packages and updates over the network. It is written in C, and the
//! Vita gets its apps in another way, so there every function returns an error.

#[cfg(not(target_os = "vita"))]
pub use original::*;

#[cfg(target_os = "vita")]
mod missing;
#[cfg(target_os = "vita")]
pub use missing::*;
