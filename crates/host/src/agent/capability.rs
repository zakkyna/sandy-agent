//! A second, closed form of run_program. It accepts no script or program
//! path. The source gets only bytes selected by the current request.
use super::*;
pub(super) use crate::capability::requested;
use crate::capability::{Data, hash};
use crate::store::setups::{Claim, Plan};
use sandy_core::policy::capability::{MAX_DATA, Preview, Selected, label};
use serde_json::json;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Use {
    capability: String,
    files: Vec<String>,
    output: String,
}

impl Turn<'_> {
    pub(super) fn offer_capabilities(&self, specs: &mut [ToolSpec]) -> Result<(), RefusalCode> {
        let store = &self.workspace.store;
        let Some(run) = specs
            .iter_mut()
            .find(|spec| spec.name == "run_program" && spec.kind == Kind::Run)
        else {
            return Ok(());
        };
        if store.tool_source.is_none() {
            return Ok(());
        }
        let now = self.workspace.clock.now();
        store.audit_tools(&store.session()?, &self.job.channel, now)?;
        let approved = store.reviews(now);
        if approved.is_empty() {
            return Ok(());
        }
        let mut names = Vec::new();
        run.description.push_str(" A private capability takes only capability, files and output, never code. Use it alone, only on files the person selected in this request. The person must approve setup first.");
        for review in approved {
            let p = review.package;
            run.description.push_str(&format!(
                " {} ({}): {} From {} to {}.",
                p.tool_id,
                p.version,
                p.purpose,
                p.accepts.join(", "),
                p.produces.join(", ")
            ));
            names.push(p.tool_id);
        }
        run.parameters = json!({"oneOf":[run.parameters, {
            "type":"object","properties":{
                "capability":{"type":"string","enum":names},
                "files":{"type":"array","items":{"type":"string"},"minItems":1,"maxItems":10},
                "output":{"type":"string"}
            },
            "required":["capability","files","output"],"additionalProperties":false
        }]});
        Ok(())
    }

    fn selection(&self, call: &Call, paths: &Paths) -> Option<(Preview, Vec<Data>)> {
        let request: Use = serde_json::from_value(call.arguments.clone()).ok()?;
        let store = &self.workspace.store;
        let package = store
            .review(&request.capability, self.workspace.clock.now())?
            .package;
        let output = request.output;
        if !(1..=10).contains(&request.files.len())
            || !label(&output)
            || output.contains(['/', '\\', ':'])
            || made_name(&output) != output
            || Path::new(&output).extension().is_none()
        {
            return None;
        }
        let current = store.asked(&self.job, 1).ok()?.pop()?;
        let selected = words(&current, paths).1;
        let placed = self.manifest()?;
        let mut files = Vec::new();
        let mut input = Vec::new();
        let mut remaining = MAX_DATA;
        for path in request.files {
            if !selected.contains(&path) || self.cancelled() {
                return None;
            }
            let item = placed.iter().find(|p| p.path.as_deref() == Some(&path))?;
            let name = path.rsplit('/').next()?;
            if !label(name)
                || files
                    .iter()
                    .any(|f: &Selected| one_name(&f.name) == one_name(name))
            {
                return None;
            }
            let path = self.folder.join(&path);
            let size = fs::symlink_metadata(&path).ok()?.len();
            remaining = remaining.checked_sub(usize::try_from(size).ok()?)?;
            let bytes = read_plain(&path).ok()?;
            if bytes.len() as u64 != size || hex(&bytes) != item.digest {
                return None;
            }
            self.workspace
                .files
                .open(&Artifact {
                    digest: item.digest.clone(),
                    size,
                })
                .ok()?;
            let media_type = self.tools.open(&path, self).ok()?.media_type;
            if !package.accepts.contains(&media_type) {
                return None;
            }
            files.push(Selected {
                name: name.into(),
                media_type: media_type.clone(),
                size,
                digest: hash(&bytes),
            });
            input.push(Data { bytes, media_type });
        }
        Some((
            Preview {
                package,
                output,
                files,
                expires_at: 0,
            },
            input,
        ))
    }

    pub(super) fn use_capability(
        &self,
        step: &StepRow,
        row: &CallRow,
        paths: &Paths,
    ) -> Result<Option<Outcome>, RefusalCode> {
        let store = &self.workspace.store;
        // As for other tool dispatch, require the previous worker to be
        // gone before inspecting files in its job folder.
        let candidate = if store.tool_source.is_some() && self.tools.end(&self.folder) {
            self.selection(&row.call, paths).map(|(preview, _)| preview)
        } else {
            None
        };
        let id = self
            .workspace
            .ids
            .id("tool_")
            .map_err(|_| RefusalCode::StorageUnavailable)?;
        let plan = store.plan_tool(
            &self.job,
            (step.seq, row.ordinal),
            candidate.clone(),
            &id,
            self.workspace.clock.now(),
        )?;
        let result = match plan {
            None | Some(Plan::Waiting) => return Ok(None),
            Some(Plan::Refused(reason)) => Outcome::Refused(reason.into()),
            Some(Plan::Start(claim)) => {
                store.hook("tool_claimed");
                let draft =
                    self.make_private_draft(&claim, &row.call, paths, candidate.as_ref())?;
                if let Some(name) = draft {
                    Outcome::Done {
                        text: format!("{RAN_WELL}A private draft is in out/{name}."),
                        pictures: Vec::new(),
                        made: vec![name],
                        unread: Vec::new(),
                        web: None,
                    }
                } else {
                    store.disable_tool(&self.job, &claim)?;
                    Outcome::Refused(
                        "The private tool is unavailable. No result can be claimed.".into(),
                    )
                }
            }
        };
        Ok(Some(result))
    }

    fn make_private_draft(
        &self,
        claim: &Claim,
        call: &Call,
        paths: &Paths,
        proposed: Option<&Preview>,
    ) -> Result<Option<String>, RefusalCode> {
        let store = &self.workspace.store;
        let now = || self.workspace.clock.now();
        if self.cancelled() || self.selection(call, paths).as_ref().map(|p| &p.0) != proposed {
            return Ok(None);
        }
        let Some(payload) = store.tool_payload(&self.job, claim, now)? else {
            return Ok(None);
        };
        store.hook("tool_obtained");
        let Some((preview, input)) = self
            .selection(call, paths)
            .filter(|(p, _)| Some(p) == proposed)
        else {
            return Ok(None);
        };
        let Some(result) = store.apply_tool(&self.job, claim, &payload, &input, now)? else {
            return Ok(None);
        };
        let Some(staged) = self.checked_draft(&preview, &result) else {
            return Ok(None);
        };
        store.hook("tool_checked");
        if self.cancelled() || !store.activate_tool(&self.job, claim, &payload, now)? {
            return Ok(None);
        }
        let output = self.folder.join("out").join(&preview.output);
        Ok(staged
            .persist_noclobber(output)
            .ok()
            .map(|_| preview.output))
    }

    fn checked_draft(&self, preview: &Preview, data: &Data) -> Option<tempfile::NamedTempFile> {
        if data.bytes.is_empty()
            || data.bytes.len() > MAX_DATA
            || !preview.package.produces.contains(&data.media_type)
        {
            return None;
        }
        let out = self.folder.join("out");
        if !fs::symlink_metadata(&out).ok()?.is_dir()
            || out.join(&preview.output).try_exists().ok()?
        {
            return None;
        }
        // Staging beside the job prevents a crash from leaving an unchecked
        // draft in out/. The normal job sweep collects interrupted staging.
        let mut file = tempfile::Builder::new()
            .prefix(".draft-")
            .suffix(&preview.output)
            .tempfile_in(&self.workspace.jobs)
            .ok()?;
        file.write_all(&data.bytes).ok()?;
        file.as_file().sync_all().ok()?;
        let opened = self.tools.open(file.path(), self).ok()?;
        (opened.media_type == data.media_type && read_plain(file.path()).ok()? == data.bytes)
            .then_some(file)
    }
}
