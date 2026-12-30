use sandy_core::policy::clock::Moment;
use sandy_core::ports::UnixMillis;

// Share the test desk with the integration tests. The prepared services it
// exercises here are never available in an installed host.
#[cfg(test)]
extern crate self as sandy_host;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../tests/common/desk.rs"]
mod desk;
#[cfg(test)]
#[path = "../tests/common/prepared.rs"]
mod prepared;
#[cfg(test)]
#[path = "../tests/common/review.rs"]
mod review;

pub mod agent;
pub mod agents;
pub mod brains;
// The simulated ChatGPT contract exists only in the library's test build.
#[cfg(test)]
#[path = "../tests/common/chatgpt.rs"]
mod brain_sign_in;
mod capability;
pub mod files;
mod names;
pub mod plugins;
pub(crate) mod projects;
pub mod services;
pub mod skills;
pub mod tools;
pub mod workspace;
mod writing;

mod frames;
#[cfg(feature = "phone-loopback")]
mod link;
#[cfg(feature = "phone-loopback")]
mod phones;
pub mod server;

pub mod backup;
pub mod restore;
pub mod store;
pub use store::{Newer, QUIET_CHECKED_MIGRATION, quiet};

// Exercise the host with a test-only source. No production injection API.
#[cfg(test)]
#[path = "../tests/approved_tool_harness/mod.rs"]
mod approved_tool_harness;

/// What the clock of this computer shows at a time.
pub fn local(now: UnixMillis) -> Moment {
    let seconds = (now.0 / 1000) as nix::libc::time_t;
    // SAFETY: tm is plain data, and both pointers are valid for the call.
    let tm = unsafe {
        let mut tm: nix::libc::tm = std::mem::zeroed();
        nix::libc::localtime_r(&seconds, &mut tm);
        tm
    };
    Moment {
        year: (tm.tm_year + 1900) as u16,
        month: (tm.tm_mon + 1) as u8,
        day: tm.tm_mday as u8,
        hour: tm.tm_hour as u8,
        minute: tm.tm_min as u8,
    }
}
