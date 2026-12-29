//! What the installer of BoltText does to a computer, without its window: put BoltText into place, bring a newer one, put
//! back what is missing, change the choices, take it all away. Everything is for the person who runs it, without an
//! administrator, and nothing outside of HKEY_CURRENT_USER is changed.
//!
//! Each of these is a list of steps (`plan`) that is made before anything is touched and then carried out (`run`). What a
//! step has done can be undone, so that a failure leaves the computer as it was. The computer itself is behind a few traits
//! (`sys`): the real Windows, or a folder that stands for it, so that the tests go through every way without touching
//! anything.
//!
//! - `payload`: the files of BoltText behind the end of the installer
//! - `state`: what is installed now
//! - `kinds`: the kinds of files that open in BoltText, and what opened them before
//! - `command`: the command `bolttext` in a terminal
//! - `former`: installations made by others: Inno Setup until 0.5, and scripts before that
//! - `leave`: how the copy in the folder of the program takes that folder away
#![cfg(windows)]

pub mod command;
pub mod error;
pub mod former;
pub mod i18n;
pub mod kinds;
pub mod leave;
pub mod payload;
pub mod plan;
pub mod reg;
pub mod run;
pub mod state;
pub mod sys;
pub mod version;

#[cfg(test)]
mod tests;

pub use error::SetupError;
pub use plan::{Action, Request};
pub use run::{Event, Outcome};
pub use state::{Installed, Options};

use payload::Payload;
use sys::System;

/// Plans and does what was asked for. The files are compared with their checksum before anything changes, and one installer
/// works at a time: two would write the same files.
pub fn perform(
    sys: &System,
    payload: Option<&Payload>,
    asked: &Request,
    on: &mut dyn FnMut(Event),
) -> Result<Outcome, SetupError> {
    let Some(_turn) = sys::take_turn(&sys.paths.install, asked.turn_wait) else {
        return Err(SetupError::Busy);
    };
    let installed = state::detect(sys);
    let plan = plan::make(sys, installed.as_ref(), payload, asked)?;
    if matches!(plan.action, Action::Install | Action::Repair) {
        let payload = payload.ok_or(SetupError::NoPayload)?;
        payload.verify(&mut |done, total| on(Event::Checking { done, total }))?;
    }
    run::execute(sys, &plan, payload, asked, on)
}

/// The choices to begin with: those of the BoltText that is there, or what most people want.
pub fn first_choices(sys: &System) -> Options {
    state::detect(sys).map(|installed| state::options_now(sys, &installed)).unwrap_or_default()
}
