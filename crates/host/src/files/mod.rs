pub(crate) mod incoming;
pub mod price_list;

pub mod inspect_pdf;
pub mod menu_pdf;

use sandy_core::work::menu::{
    ExpectedMenu, MenuContext, ObservedMenu, Proposal, SourceVersion, Verification,
    VerificationStatus, verify_result,
};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedIdentity {
    pub version: String,
    pub digest: String,
}

pub enum PreparedMenu {
    Checked {
        bytes: Vec<u8>,
        verification: Verification,
    },
    Held {
        last_checked: Option<CheckedIdentity>,
        verification: Option<Verification>,
    },
}

pub fn prepare_menu(
    source_bytes: &[u8],
    authorized_source: &SourceVersion,
    instruction: &str,
    title: &str,
    proposal: &Proposal,
    proposed: Option<menu_pdf::MenuDocument>,
    last_checked: Option<CheckedIdentity>,
) -> PreparedMenu {
    let held = || PreparedMenu::Held {
        last_checked: last_checked.clone(),
        verification: None,
    };
    let source = match price_list::read_price_list(
        source_bytes,
        &authorized_source.source_id,
        &authorized_source.version,
        price_list::DeclaredFormat::default(),
    ) {
        Ok(v) => v,
        Err(_) => return held(),
    };
    let expected = match ExpectedMenu::from_instruction(
        instruction,
        &MenuContext {
            original: source.clone(),
            approved: None,
            confirmed: Vec::new(),
        },
    ) {
        Ok(v) => v.with_title(title),
        Err(_) => return held(),
    };
    let Some(proposed) = proposed else {
        let observed = ObservedMenu {
            source: authorized_source.clone(),
            page_count: 0,
            bare_pages: 0,
            page_size: (0.0, 0.0),
            title: None,
            rows: Vec::new(),
            output_digest: String::new(),
        };
        let verification = verify_result(&expected, &observed, proposal);
        return PreparedMenu::Held {
            last_checked,
            verification: Some(verification),
        };
    };
    let bytes = match menu_pdf::write_menu_pdf(&proposed) {
        Ok(v) => v,
        Err(_) => return held(),
    };
    let verification = match verify_saved(&bytes, authorized_source, &expected, proposal) {
        Some((value, _)) => value,
        None => return held(),
    };
    if matches!(verification.status, VerificationStatus::Checked { .. }) {
        PreparedMenu::Checked {
            bytes,
            verification,
        }
    } else {
        PreparedMenu::Held {
            last_checked,
            verification: Some(verification),
        }
    }
}
pub mod artifacts;

pub(crate) fn verify_saved(
    bytes: &[u8],
    source: &SourceVersion,
    expected: &ExpectedMenu,
    proposal: &Proposal,
) -> Option<(Verification, inspect_pdf::ObservedDocument)> {
    let parsed = inspect_pdf::inspect_pdf(bytes).ok()?;
    let digest = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let observed = ObservedMenu {
        source: source.clone(),
        page_count: parsed.page_count,
        bare_pages: parsed.bare_pages,
        page_size: parsed.page_size,
        title: parsed.title.clone(),
        rows: parsed.rows.clone(),
        output_digest: digest,
    };
    Some((verify_result(expected, &observed, proposal), parsed))
}
