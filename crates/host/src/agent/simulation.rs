//! The simulator has no path through the ordinary tool runner.
use super::*;
use crate::store::sends::{Plan, TOOL};
use sandy_core::policy::address::invisible;
use sandy_core::policy::simulation::{ACCOUNT, Attachment, Preview, Status, readable, recipients};

pub(super) fn spec() -> ToolSpec {
    ToolSpec {
        name: TOOL.into(),
        kind: Kind::Send,
        description: "Rehearse one simulated message ONLY when the person asks for a simulation. No real delivery, no charges. Use fictional recipients at example.invalid such as ayu@example.invalid, the full text, and exact paths of chat files in attached/ or results/ (or an empty list). Call alone. The person sees the preview and must agree. Never report real delivery.".into(),
        parameters: serde_json::json!({
            "type":"object",
            "properties":{
                "recipients":{"type":"array","items":{"type":"string"}},
                "text":{"type":"string"},
                "attachments":{"type":"array","items":{"type":"string"}}
            },
            "required":["recipients","text","attachments"],
            "additionalProperties":false
        }),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Draft {
    recipients: Vec<String>,
    text: String,
    attachments: Vec<String>,
}

pub(super) fn outcome(status: Status) -> Outcome {
    match status {
        Status::Accepted => Outcome::Done {
            text: "The simulator accepted the preview the person approved. The person may have edited it. Nothing went to a real recipient.".into(),
            made: Vec::new(),
            unread: Vec::new(),
            pictures: Vec::new(),
            web: None,
        },
        Status::Uncertain => Outcome::Refused(
            "Not certain whether the simulator accepted this. Do not try again.".into(),
        ),
        _ => Outcome::Refused("The simulation was canceled. Nothing was sent.".into()),
    }
}

impl Turn<'_> {
    fn preview(&self, call: &Call) -> Option<Preview> {
        let draft: Draft = serde_json::from_value(call.arguments.clone()).ok()?;
        if !recipients(&draft.recipients) || !readable(&draft.text) || draft.attachments.len() > 10
        {
            return None;
        }
        let mut attachments = Vec::new();
        let placed = self.manifest()?;
        for path in draft.attachments {
            let copy = placed
                .iter()
                .find(|item| item.path.as_deref() == Some(path.as_str()))?;
            let name = path.rsplit('/').next()?;
            if name.trim().is_empty()
                || name.contains('\\')
                || name.chars().any(invisible)
                || attachments.iter().any(|f: &Attachment| f.name == name)
            {
                return None;
            }
            let bytes = read_plain(&self.folder.join(&path)).ok()?;
            if hex(&bytes) != copy.digest {
                return None;
            }
            let size = bytes.len() as u64;
            drop(bytes);
            self.workspace
                .files
                .open(&Artifact {
                    digest: copy.digest.clone(),
                    size,
                })
                .ok()?;
            attachments.push(Attachment {
                name: name.into(),
                size,
                digest: format!("sha256:{}", copy.digest),
            });
        }
        Some(Preview {
            account: ACCOUNT.into(),
            recipients: draft.recipients,
            text: draft.text,
            attachments,
            cost: 0,
            expires_at: 0,
            may_have_sent: false,
        })
    }

    /// None leaves the loop at a question, or when the job is no longer ours.
    pub(super) fn simulate(
        &self,
        step: &StepRow,
        row: &CallRow,
    ) -> Result<Option<Outcome>, RefusalCode> {
        if step.calls.len() != 1 {
            return Ok(Some(Outcome::Refused(
                "Ask for a simulation on its own.".into(),
            )));
        }
        let store = &self.workspace.store;
        let now = self.workspace.clock.now();
        let draft = self.preview(&row.call);
        let id = self
            .workspace
            .ids
            .id("sim_")
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let plan = store.plan_send(&self.job, (step.seq, row.ordinal), draft.clone(), &id, now)?;
        let outcome = match plan {
            None => return Ok(None),
            Some(Plan::Waiting) => {
                store.hook("simulation_asked");
                return Ok(None);
            }
            Some(Plan::Refused(words)) => Outcome::Refused(words.into()),
            Some(Plan::Claimed(claim)) => {
                let root = self
                    .workspace
                    .jobs
                    .parent()
                    .ok_or(RefusalCode::StorageUnavailable)?;
                outcome(store.handoff(
                    root,
                    &self.job,
                    &claim,
                    || self.preview(&row.call) == draft,
                    || (!self.workspace.closed()).then(|| self.workspace.clock.now()),
                )?)
            }
        };
        Ok(Some(outcome))
    }
}
