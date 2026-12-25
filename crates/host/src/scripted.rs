//! A scripted stand-in for the model that T08b brings. It understands only the
//! phrasings Core can ground and writes the list itself. server.rs names it in
//! exactly one place, which is where the model replaces it.
use crate::files::menu_pdf::{MenuDocument, unprintable, write_menu_pdf};
use sandy_core::ports::{
    Assignment, Cancellation, Heard, Interpreter, Reading, Said, Worker, WorkerProposal,
    WorkerReply,
};
use sandy_core::work::menu::{
    Asked, Proposal, asked, for_total, has_sum_line, reads_as_request, wants_total,
};
use serde_json::json;
use sha2::{Digest, Sha256};

pub struct Scripted;

/// What works here is for the host to say, which knows the chat.
const CANNOT: Said = Said::CannotDoYet {
    name: None,
    amount: None,
};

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
                        let with_total = wants_total(&heard.text, name) || has_sum_line(list);
                        let language = language(heard);
                        let spoken = heard.text.to_lowercase();
                        // "bulan ini" comes with Indonesian dates, day first.
                        let other_months = spoken.contains("bulan ini") && list.several_months
                            || spoken.contains("this month") && list.several_months_either_way;
                        let added_up = if with_total {
                            for_total(list.clone())
                        } else {
                            Ok(list.clone())
                        };
                        match added_up {
                            Err(question) => unclear(question.detail()),
                            Ok(_) if other_months => unclear(json!({"code":"several_months"})),
                            Ok(added) if unprintable(&added).is_some() => unclear(
                                json!({"code":"unprintable_name","item":unprintable(&added)}),
                            ),
                            Ok(_) => {
                                return Reading::MakeList {
                                    source_id: file.source_id.clone(),
                                    language: language.into(),
                                    with_total,
                                };
                            }
                        }
                    }
                    Err(question) if asked => unclear(question.detail()),
                    _ => CANNOT,
                }
            }
            [_, _, ..] if asked => Said::OneFileOnly,
            _ => CANNOT,
        };
        Reading::Say(said)
    }
    fn scripted(&self) -> bool {
        true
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
        for change in &assignment.changes {
            let Some(row) = list.rows.get_mut(change.position as usize) else {
                return WorkerReply::Failed;
            };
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
                // Also one that changes nothing: the check expects what was asked.
                changes: assignment.changes.clone(),
                operation: assignment.instruction.clone(),
                output_digest,
            },
            output,
        })
    }
}
