//! Stands in for the crate of the same name, which needs `openat` and others that the
//! Vita lacks. Holds only what NSH uses of it. The Vita has no symbolic links, so a path
//! without `..` cannot leave its directory.
//!
//! On a computer, where our tests run, it is the real one.

#[cfg(target_os = "vita")]
pub mod fs;
#[cfg(target_os = "vita")]
pub mod time;

#[cfg(not(target_os = "vita"))]
pub use real::*;

#[cfg(target_os = "vita")]
pub struct AmbientAuthority(());

#[cfg(target_os = "vita")]
pub fn ambient_authority() -> AmbientAuthority {
    AmbientAuthority(())
}
