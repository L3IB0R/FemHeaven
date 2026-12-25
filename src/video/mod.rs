#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "android", test))]
mod mp4fix;
#[cfg(target_os = "android")]
pub use android::*;

#[cfg(not(target_os = "android"))]
mod desktop;
#[cfg(not(target_os = "android"))]
pub use desktop::*;
