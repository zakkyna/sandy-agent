//! A host-only source for reviewed data. The normal build supplies none.
//! The model, protocol and saved chats cannot create review or probe evidence.
use sandy_core::policy::capability::{Package, digest, tool_id};
use sandy_core::ports::UnixMillis;
use serde::Serialize;

/// The presence of the reserved key selects the private gate, even for
/// malformed arguments. Never fall back to the ordinary program runner.
pub(crate) fn requested(call: &sandy_core::agent::Call) -> bool {
    call.tool == "run_program" && call.arguments.get("capability").is_some()
}

pub(crate) fn hash(bytes: &[u8]) -> String {
    format!("sha256:{}", crate::agent::hex(bytes))
}

/// An independent review covers all package fields, including publisher,
/// pinned source, license, size, cost, access, formats and the byte digest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Review {
    pub package: Package,
    pub prepared_by: String,
    pub checked_by: String,
    pub checked_manifest: String,
    pub report_id: String,
    pub isolation_profile: String,
    pub sample_digest: String,
    pub valid_until: u64,
    pub withdrawn: bool,
}

impl Review {
    /// Material associated with the source's review record. This checks
    /// correspondence, not reviewer identity. A digest is never an approval.
    pub(crate) fn manifest(&self) -> Option<String> {
        let fields = (
            &self.package,
            &self.prepared_by,
            &self.checked_by,
            &self.report_id,
            &self.isolation_profile,
            &self.sample_digest,
            self.valid_until,
        );
        serde_json::to_vec(&fields).ok().map(|bytes| hash(&bytes))
    }

    fn current(&self, now: UnixMillis) -> bool {
        !self.withdrawn
            && now.0 < self.valid_until
            && self.package.eligible()
            && self.prepared_by != self.checked_by
            && [
                &self.prepared_by,
                &self.checked_by,
                &self.report_id,
                &self.isolation_profile,
            ]
            .into_iter()
            .all(|id| tool_id(id))
            && digest(&self.sample_digest)
            && self.manifest().as_ref() == Some(&self.checked_manifest)
    }
    pub fn matches(&self, payload: &[u8]) -> bool {
        payload.len() as u64 == self.package.size && hash(payload) == self.package.digest
    }
    pub fn isolated(&self, probe: &Probe) -> bool {
        probe.profile == self.isolation_profile
            && probe.package == self.package.digest
            && probe.only_selected
            && probe.no_network
            && probe.no_children
            && probe.sample_digest == self.sample_digest
    }
}

/// Evidence from a harmless, fixed sample. A failed or missing observation
/// blocks the first run and every subsequent use.
pub(crate) struct Probe {
    pub profile: String,
    pub package: String,
    pub only_selected: bool,
    pub no_network: bool,
    pub no_children: bool,
    pub sample_digest: String,
}

pub(crate) struct Data {
    pub media_type: String,
    pub bytes: Vec<u8>,
}

/// No executable paths, shell commands, user directories or network options.
/// Only an inert in-memory connector exists, confined to the test build.
pub(crate) trait Source: Send + Sync {
    fn reviews(&self) -> Vec<Review>;
    fn obtain(&self, package: &Package) -> Option<Vec<u8>>;
    fn probe(&self, package: &[u8], sample: &[u8]) -> Option<Probe>;
    fn apply(&self, package: &[u8], inputs: &[Data]) -> Option<Data>;
}

impl crate::store::Store {
    pub(crate) fn reviews(&self, now: UnixMillis) -> Vec<Review> {
        let Some(source) = self.tool_source.as_ref() else {
            return Vec::new();
        };
        let all = source.reviews();
        all.iter()
            .filter(|one| {
                one.current(now)
                    && all
                        .iter()
                        .filter(|other| one.package.tool_id == other.package.tool_id)
                        .count()
                        == 1
            })
            .cloned()
            .collect()
    }

    pub(crate) fn review(&self, id: &str, now: UnixMillis) -> Option<Review> {
        self.reviews(now)
            .into_iter()
            .find(|r| r.package.tool_id == id)
    }
}
