//! Finds secrets in the histories of shells and other programs.
#![deny(unsafe_code)]

pub mod cli;
pub mod detect;
pub mod edit;
pub mod format;
pub mod guard;
pub mod history;
pub mod mask;
pub mod numbered;
pub mod open;
pub mod problem;
pub mod program;
pub mod report;
pub mod save;
pub mod settings;
pub mod source;
pub mod words;
