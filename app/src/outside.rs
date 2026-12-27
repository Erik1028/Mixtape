//! Starting other programs.
#![cfg_attr(not(windows), allow(unsafe_code))]

use std::ffi::OsStr;
use std::process::Command;

/// A program that can be asked to end, as any other. Where there is no Windows this one keeps such signs back for a thread
/// of its own (see [`crate::ipod::hold_endings`]), and what it starts would do the same.
pub fn program(name: impl AsRef<OsStr>) -> Command {
    #[cfg_attr(windows, allow(unused_mut))]
    let mut command = Command::new(name);
    #[cfg(not(windows))]
    {
        let let_through = || {
            crate::ipod::let_endings_through();
            Ok(())
        };
        // SAFETY: between the two programs it does one plain call, which is allowed there.
        unsafe { std::os::unix::process::CommandExt::pre_exec(&mut command, let_through) };
    }
    command
}

#[cfg(all(test, not(windows)))]
mod tests {
    #[test]
    fn it_can_be_asked_to_end() {
        crate::ipod::hold_endings();
        let mut sleeps = super::program("sleep").arg("20").spawn().unwrap();
        let began = std::time::Instant::now();
        // SAFETY: a sign to the program that was started just now.
        unsafe { libc::kill(sleeps.id() as i32, libc::SIGTERM) };
        assert!(!sleeps.wait().unwrap().success() && began.elapsed().as_secs() < 10);
    }
}
