//! What is known about the Codex CLI.
use super::{Adapter, Product};

pub(super) const CODEX: Adapter = Adapter {
    product: Product::Codex,
    name: "codex",
    team: "2DC432GLL2",
    signing: "codex",
    places: &[
        "/opt/homebrew/bin/codex",
        "/usr/local/bin/codex",
        "/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex",
    ],
};
