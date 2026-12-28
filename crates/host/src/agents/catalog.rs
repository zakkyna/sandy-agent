//! What is known about each program: where its installers put it, who signs it,
//! how it is spoken to and what it writes of its own. A new program is one entry
//! here when it speaks the Agent Client Protocol.
use sandy_core::protocol_chat::Assistant;

pub(super) struct Adapter {
    pub assistant: Assistant,
    /// Part of the connection id: never change it.
    pub name: &'static str,
    /// The Apple Team ID and signing identifier of the genuine program. None for
    /// one that comes as a script or whose signature is not known yet.
    pub signed: Option<(&'static str, &'static str)>,
    /// Where its installers put it. "~/" is the person's home folder. The
    /// search path is never walked.
    pub places: &'static [&'static str],
    /// The command it has when it was installed with Node's npm.
    pub npm: Option<&'static str>,
    pub speaks: Speaks,
    /// What it keeps for itself in the home folder. It can write nowhere else
    /// there.
    pub own: &'static [&'static str],
    pub sign_in: SignIn,
}

/// How the person signs in to it.
pub(super) enum SignIn {
    /// In a Terminal window: the program itself, asked this.
    Here(&'static [&'static str]),
    /// In a Terminal window: another program of the same folder.
    Beside(&'static str, &'static [&'static str]),
    /// In the window of the app it is a part of.
    Window,
}

pub(super) enum Speaks {
    /// The Agent Client Protocol over standard input and output, the same for
    /// every program: <https://agentclientprotocol.com>.
    Acp {
        args: &'static [&'static str],
        env: &'static [(&'static str, &'static str)],
    },
    /// Claude Code's own print mode.
    Claude,
    /// Codex's own `exec`.
    Codex,
}

const fn acp(args: &'static [&'static str]) -> Speaks {
    Speaks::Acp { args, env: &[] }
}

/// The places most installers use.
macro_rules! usual {
    ($command:literal $(, $more:literal)*) => {
        &[
            $($more,)*
            concat!("~/.local/bin/", $command),
            concat!("/opt/homebrew/bin/", $command),
            concat!("/usr/local/bin/", $command),
            concat!("~/.npm-global/bin/", $command),
            concat!("~/.volta/bin/", $command),
            concat!("~/.bun/bin/", $command),
        ]
    };
}

pub(super) const ADAPTERS: [Adapter; 14] = [
    Adapter {
        assistant: Assistant::Chatgpt,
        name: "codex",
        signed: Some(("2DC432GLL2", "codex")),
        places: &[
            "/opt/homebrew/bin/codex",
            "/usr/local/bin/codex",
            "/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex",
        ],
        npm: None,
        speaks: Speaks::Codex,
        own: &["~/.codex"],
        sign_in: SignIn::Here(&["login"]),
    },
    Adapter {
        assistant: Assistant::Claude,
        name: "claude-code",
        signed: Some(("Q6L2SF6YDW", "com.anthropic.claude-code")),
        places: &[
            "~/.local/bin/claude",
            "/opt/homebrew/bin/claude",
            "/usr/local/bin/claude",
        ],
        npm: None,
        speaks: Speaks::Claude,
        own: &["~/.claude", "~/.claude.json"],
        sign_in: SignIn::Here(&["auth", "login"]),
    },
    Adapter {
        assistant: Assistant::Gemini,
        name: "antigravity",
        signed: Some(("EQHXZ8M8AV", "cli")),
        places: &["~/.local/bin/agy"],
        npm: None,
        speaks: acp(&["acp"]),
        own: &["~/.gemini", "~/.antigravity"],
        sign_in: SignIn::Here(&[]),
    },
    Adapter {
        assistant: Assistant::Gemini,
        name: "gemini-cli",
        signed: None,
        places: usual!("gemini"),
        npm: Some("gemini"),
        speaks: acp(&["--acp"]),
        own: &["~/.gemini"],
        sign_in: SignIn::Here(&[]),
    },
    Adapter {
        assistant: Assistant::Copilot,
        name: "copilot",
        signed: None,
        places: usual!("copilot"),
        npm: Some("copilot"),
        speaks: acp(&[
            "--acp",
            "--available-tools=",
            "--no-custom-instructions",
            "--disable-builtin-mcps",
            "--no-auto-update",
            "--no-remote",
        ]),
        own: &["~/.copilot"],
        sign_in: SignIn::Here(&["login"]),
    },
    Adapter {
        assistant: Assistant::Grok,
        name: "grok",
        signed: Some(("5Y6N3AJ54S", "xai-grok-pager")),
        places: usual!("grok", "~/.grok/bin/grok"),
        npm: None,
        speaks: acp(&["agent", "--no-leader", "stdio"]),
        own: &["~/.grok"],
        sign_in: SignIn::Here(&["login"]),
    },
    Adapter {
        assistant: Assistant::Meta,
        name: "muse",
        signed: None,
        places: usual!("muse", "~/.muse/bin/muse"),
        npm: Some("muse"),
        speaks: Speaks::Acp {
            args: &["acp"],
            env: &[("MUSE_EXPERIMENTAL_ACP", "on")],
        },
        own: &["~/.muse", "~/.config/muse"],
        sign_in: SignIn::Here(&[]),
    },
    Adapter {
        assistant: Assistant::Deepseek,
        name: "deepseek-harness",
        signed: None,
        places: &["/Applications/DeepSeek Harness.app/Contents/Resources/runtime/cli/bin/dsh"],
        npm: None,
        speaks: acp(&["--profile", "acp"]),
        own: &["~/.dsh", "~/Library/Application Support/DeepSeek Harness"],
        sign_in: SignIn::Window,
    },
    Adapter {
        assistant: Assistant::Kimi,
        name: "kimi",
        signed: None,
        places: usual!("kimi", "~/.kimi/bin/kimi"),
        npm: Some("kimi"),
        speaks: acp(&["acp"]),
        own: &["~/.kimi", "~/.kimi-code"],
        sign_in: SignIn::Here(&[]),
    },
    Adapter {
        assistant: Assistant::Qwen,
        name: "qwen",
        signed: None,
        places: usual!("qwen"),
        npm: Some("qwen"),
        speaks: acp(&["--acp"]),
        own: &["~/.qwen"],
        sign_in: SignIn::Here(&["auth"]),
    },
    Adapter {
        assistant: Assistant::Cursor,
        name: "cursor",
        signed: None,
        places: usual!("cursor-agent"),
        npm: None,
        speaks: acp(&["acp"]),
        own: &["~/.cursor", "~/.config/cursor"],
        sign_in: SignIn::Here(&["login"]),
    },
    Adapter {
        assistant: Assistant::Mistral,
        name: "mistral-vibe",
        signed: None,
        places: usual!("vibe-acp"),
        npm: None,
        speaks: acp(&[]),
        own: &["~/.vibe"],
        sign_in: SignIn::Beside("vibe", &["--setup"]),
    },
    Adapter {
        assistant: Assistant::Goose,
        name: "goose",
        signed: None,
        places: usual!("goose"),
        npm: None,
        speaks: acp(&["acp"]),
        own: &["~/.config/goose", "~/.local/share/goose"],
        sign_in: SignIn::Here(&["configure"]),
    },
    Adapter {
        assistant: Assistant::Kiro,
        name: "kiro",
        signed: None,
        places: usual!("kiro-cli"),
        npm: None,
        speaks: acp(&["acp"]),
        own: &["~/.kiro", "~/Library/Application Support/kiro-cli"],
        sign_in: SignIn::Here(&["login"]),
    },
];
