//! The general tools. Everything they touch lies in the folder of one job.
use sandy_core::agent::{Call, Opened, Outcome, ToolSpec, Tools};
use sandy_core::ports::Cancellation;
use std::path::Path;

/// The tools of this computer.
#[derive(Default)]
pub struct Toolbox {}

impl Toolbox {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Tools for Toolbox {
    fn specs(&self) -> Vec<ToolSpec> {
        Vec::new()
    }
    fn about(&self, _folder: &Path, _call: &Call) -> Vec<String> {
        Vec::new()
    }
    fn run(&self, _folder: &Path, call: &Call, _stop: &dyn Cancellation) -> Outcome {
        Outcome::Refused(format!("There is no tool named {}.", call.tool))
    }
    fn open(&self, _file: &Path) -> Result<Opened, String> {
        Err("This file cannot be opened.".into())
    }
}
