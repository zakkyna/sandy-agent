//! A scripted stand-in for the model that T08b brings. It understands only the
//! phrasings Core can ground and writes the list itself. server.rs names it in
//! exactly one place, which is where the model replaces it.
use crate::files::menu_pdf::{MenuDocument, MenuPdfError, title_for, write_menu_pdf};
use sandy_core::ports::{
    Assignment, Cancellation, Heard, Interpreter, Reading, Said, Worker, WorkerProposal,
    WorkerReply,
};
use sandy_core::work::menu::{
    Asked, PriceList, Proposal, Rupiah, asked, for_total, reads_as_request, wants_total,
};
use serde_json::json;
use sha2::{Digest, Sha256};

pub struct Scripted;

impl Interpreter for Scripted {
    fn interpret(&self, heard: &Heard) -> Reading {
        let name = match heard.files.as_slice() {
            [file] => file.name.as_str(),
            _ => "",
        };
        let wanted = asked(&heard.text, name);
        let asked = wanted.is_some();
        let said = match heard.files.as_slice() {
            [] if wanted == Some(Asked::Change) => return Reading::Change,
            [] if asked => Said::NeedsFile,
            [file] => {
                let unclear = |reason| Said::FileUnclear {
                    name: file.name.clone(),
                    reason,
                };
                match &file.list {
                    // Offering to make a list of an unreadable file would only fail.
                    Err(question) if heard.text.trim().is_empty() => unclear(question.detail()),
                    Ok(_) if heard.text.trim().is_empty() => Said::WhatToDo {
                        name: file.name.clone(),
                    },
                    Ok(list) if reads_as_request(&heard.text, list) => {
                        let with_total = wants_total(&heard.text, name);
                        let language = language(heard);
                        let spoken = heard.text.to_lowercase();
                        // "bulan ini" comes with Indonesian dates, day first.
                        let other_months = spoken.contains("bulan ini") && list.several_months
                            || spoken.contains("this month") && list.several_months_either_way;
                        let printed = if with_total {
                            for_total(list.clone())
                        } else {
                            Ok(list.clone())
                        };
                        match printed {
                            Err(question) => unclear(question.detail()),
                            Ok(_) if other_months => unclear(json!({"code":"several_months"})),
                            Ok(printed) => match unfit(&printed, with_total, name, language) {
                                Some(code) => unclear(json!({"code":code})),
                                None => {
                                    return Reading::MakeList {
                                        source_id: file.source_id.clone(),
                                        language: language.into(),
                                        with_total,
                                    };
                                }
                            },
                        }
                    }
                    Err(question) if asked => unclear(question.detail()),
                    _ => Said::CannotDoYet,
                }
            }
            [_, _, ..] if asked => Said::OneFileOnly,
            _ => Said::CannotDoYet,
        };
        Reading::Say(said)
    }
    fn scripted(&self) -> bool {
        true
    }
}

/// Why the list does not fit the one page the writer makes, if it does not.
fn unfit(list: &PriceList, with_total: bool, name: &str, language: &str) -> Option<&'static str> {
    let sum = list
        .rows
        .iter()
        .fold(0, |sum: u64, row| sum.saturating_add(row.amount.0));
    match write_menu_pdf(&MenuDocument {
        title: title_for(name, language),
        language: language.into(),
        total: with_total.then_some(Rupiah(sum)),
        list: list.clone(),
    }) {
        Err(MenuPdfError::TooManyRows) => Some("too_many_rows"),
        Err(MenuPdfError::NameTooLong) => Some("name_too_long"),
        _ => None,
    }
}

fn language(heard: &Heard) -> &'static str {
    const INDONESIAN: [&str; 22] = [
        "ubah",
        "ganti",
        "harga",
        "naikkan",
        "turunkan",
        "samakan",
        "buat",
        "buatkan",
        "buatin",
        "bikin",
        "bikinkan",
        "bikinin",
        "jadikan",
        "rapikan",
        "susun",
        "cetak",
        "jumlahkan",
        "tolong",
        "coba",
        "bisa",
        "hanya",
        "jangan",
    ];
    match heard.output_language.as_deref() {
        Some("en") => "en",
        Some("id") => "id",
        _ => {
            let first = heard.text.split_whitespace().next().unwrap_or_default();
            if INDONESIAN.contains(&first.to_lowercase().as_str()) {
                "id"
            } else {
                "en"
            }
        }
    }
}

impl Worker for Scripted {
    fn scripted(&self) -> bool {
        true
    }
    fn run(&self, assignment: &Assignment, cancellation: &dyn Cancellation) -> WorkerReply {
        let mut list = assignment.base.clone();
        let mut changes = Vec::new();
        for change in &assignment.changes {
            let Some(row) = list.rows.get_mut(change.position as usize) else {
                return WorkerReply::Failed;
            };
            if row.amount != change.amount {
                changes.push(change.clone());
            }
            row.amount = change.amount;
        }
        if cancellation.cancelled() {
            return WorkerReply::Failed;
        }
        let Ok(output) = write_menu_pdf(&MenuDocument {
            title: assignment.title.clone(),
            language: assignment.language.clone(),
            list,
            total: assignment.total,
        }) else {
            return WorkerReply::Failed;
        };
        let output_digest = Sha256::digest(&output)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        WorkerReply::Proposal(WorkerProposal {
            proposal: Proposal {
                source: assignment.base.source.clone(),
                changes,
                operation: assignment.instruction.clone(),
                output_digest,
            },
            output,
        })
    }
}
