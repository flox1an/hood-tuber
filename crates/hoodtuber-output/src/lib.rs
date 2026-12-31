//! How the finished picture reaches OBS. A new way needs one type that
//! implements [`AvatarOutput`] and a line in [`create`].
#[cfg(target_os = "macos")]
#[macro_use]
extern crate objc;

#[cfg(target_os = "windows")]
mod spout;
#[cfg(target_os = "macos")]
mod syphon;

use hoodtuber_engine::AvatarOutput;

/// Name under which other programs see the picture.
#[cfg(any(target_os = "macos", target_os = "windows"))]
const SENDER: &str = "HoodTuber";

/// The output of this platform. Linux captures a window instead.
pub fn create() -> Option<Box<dyn AvatarOutput>> {
    #[cfg(target_os = "macos")]
    return Some(Box::new(syphon::SyphonOutput::new(SENDER)));
    #[cfg(target_os = "windows")]
    return Some(Box::new(spout::SpoutOutput::new(SENDER)));
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    None
}
