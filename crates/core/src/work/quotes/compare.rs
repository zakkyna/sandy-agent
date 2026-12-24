use super::*;
use crate::work::menu::{CheckState, VerificationStatus};

pub const QUOTES_PURPOSE: &str = "quotes_compared";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProposedFact {
    pub kind: FactKind,
    pub value: u64,
    pub words: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuoteProposal {
    pub source: SourceVersion,
    pub facts: Vec<ProposedFact>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComparisonProposal {
    pub quantity: u64,
    pub quantity_words: String,
    pub quotes: [QuoteProposal; 2],
}

pub struct QuoteJob<'a> {
    pub request: &'a str,
    pub pinned: [&'a SourceVersion; 2],
    pub quotes: [&'a QuoteText; 2],
    pub today: Day,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Figures {
    pub packs: u64,
    pub units: u64,
    pub goods: Rupiah,
    pub total: Option<Rupiah>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComparedOffer {
    pub offer: Offer,
    pub figures: Option<Figures>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Cheaper { side: Side, saving: Rupiah },
    Tie,
    DependsOnDelivery { side: Side, break_even: Rupiah },
    CheaperAtLeast { side: Side, at_least: Rupiah },
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuoteCheck {
    pub name: &'static str,
    pub side: Option<Side>,
    pub state: CheckState,
    pub expected: String,
    pub found: String,
}

/// The outcome is final only when `open` is empty; otherwise it holds for the
/// listed figures and `open` names what is missing; `open[0]` is the one
/// question to ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comparison {
    pub need: Option<Need>,
    pub offers: [ComparedOffer; 2],
    pub outcome: Outcome,
    pub open: Vec<OpenFact>,
    pub checks: Vec<QuoteCheck>,
    pub status: VerificationStatus,
}

fn check(
    name: &'static str,
    side: Option<Side>,
    state: CheckState,
    expected: String,
    found: String,
) -> QuoteCheck {
    QuoteCheck {
        name,
        side,
        state,
        expected,
        found,
    }
}

fn version(s: &SourceVersion) -> String {
    format!("{}@{} {}", s.source_id, s.version, s.digest)
}

fn pair(kind: FactKind, value: u64) -> String {
    format!("{}={}", kind.code(), value)
}

fn occurrences<'a>(
    text: &'a str,
    words: &'a str,
) -> impl Iterator<Item = std::ops::Range<usize>> + 'a {
    text.match_indices(words)
        .filter(move |_| !words.is_empty())
        .map(move |(i, _)| i..i + words.len())
}

fn contains(outer: &std::ops::Range<usize>, inner: &std::ops::Range<usize>) -> bool {
    outer.start <= inner.start && outer.end >= inner.end
}

fn gap_line(offer: &Offer, line: u32) -> bool {
    offer.open.iter().any(|o| {
        !matches!(
            o.kind,
            OpenKind::MinimumOrder
                | OpenKind::PriceExpired
                | OpenKind::ValidityUnclear
                | OpenKind::OtherTerm
        ) && o.places.iter().any(|p| p.line == line)
    })
}

fn occurrence_gap(text: &str, range: &std::ops::Range<usize>, offer: &Offer) -> bool {
    let bytes = text.as_bytes();
    let start_line = bytes[..range.start].iter().filter(|&&b| b == b'\n').count() as u32 + 1;
    let end_idx = range.end.saturating_sub(1).max(range.start);
    let end_line = bytes[..end_idx].iter().filter(|&&b| b == b'\n').count() as u32 + 1;
    (start_line..=end_line).any(|n| gap_line(offer, n))
}

fn empty_offer(q: &QuoteText) -> Offer {
    Offer {
        source: q.source.clone(),
        facts: Vec::new(),
        pack_size: None,
        pack_price: None,
        delivery: None,
        open: Vec::new(),
    }
}

pub fn compare(job: &QuoteJob, proposal: &ComparisonProposal) -> Comparison {
    let need_result = read_need(job.request);
    let need = need_result.as_ref().ok().cloned();
    let sides = [Side::First, Side::Second];
    let mut offers = std::array::from_fn(|i| ComparedOffer {
        offer: need.as_ref().map_or_else(
            || empty_offer(job.quotes[i]),
            |n| read::read_offer_on(job.quotes[i], &n.item, sides[i], Some(job.today)),
        ),
        figures: None,
    });

    let mut open = Vec::new();
    if let Err(gap) = need_result {
        open.push(gap);
    }
    if need.is_some() && job.quotes[0].source.digest == job.quotes[1].source.digest {
        open.push(OpenFact {
            kind: OpenKind::SameQuote,
            side: None,
            places: Vec::new(),
        });
    }

    let mut checks = Vec::new();
    for i in 0..2 {
        let pinned = job.pinned[i];
        let current = &job.quotes[i].source;
        let proposed = &proposal.quotes[i].source;
        let found = if current != pinned { current } else { proposed };
        let state = if current == pinned && proposed == pinned {
            CheckState::Pass
        } else {
            CheckState::Fail
        };
        checks.push(check(
            "source_unchanged",
            Some(sides[i]),
            state,
            version(pinned),
            version(found),
        ));
    }

    checks.push(if let Some(n) = &need {
        let supported =
            occurrences(job.request, &proposal.quantity_words).any(|r| contains(&r, &n.range));
        let state = if n.quantity == proposal.quantity && supported {
            CheckState::Pass
        } else {
            CheckState::Fail
        };
        let found = if n.quantity == proposal.quantity && !supported {
            proposal.quantity_words.clone()
        } else {
            proposal.quantity.to_string()
        };
        check(
            "quantity_supported",
            None,
            state,
            n.quantity.to_string(),
            found,
        )
    } else {
        check(
            "quantity_supported",
            None,
            CheckState::Missing,
            String::new(),
            proposal.quantity.to_string(),
        )
    });

    for i in 0..2 {
        if need.is_none() {
            checks.push(check(
                "facts_supported",
                Some(sides[i]),
                CheckState::Missing,
                String::new(),
                String::new(),
            ));
            continue;
        }
        let offer = &offers[i].offer;
        let text = &job.quotes[i].text;
        let facts = &proposal.quotes[i].facts;
        if facts.len() > 50 {
            checks.push(check(
                "facts_supported",
                Some(sides[i]),
                CheckState::Fail,
                "50".into(),
                facts.len().to_string(),
            ));
            continue;
        }
        let bad = facts.iter().find(|p| {
            let ranges: Vec<_> = occurrences(text, &p.words).collect();
            let passes = offer.facts.iter().any(|f| {
                f.kind == p.kind
                    && f.value == p.value
                    && ranges.iter().any(|r| contains(r, &f.range))
            });
            let ignored = ranges.iter().any(|r| occurrence_gap(text, r, offer));
            !passes && !ignored
        });
        if let Some(p) = bad {
            let ranges: Vec<_> = occurrences(text, &p.words).collect();
            let expected = offer
                .facts
                .iter()
                .find(|f| ranges.iter().any(|r| contains(r, &f.range)))
                .map_or_else(String::new, |f| pair(f.kind, f.value));
            checks.push(check(
                "facts_supported",
                Some(sides[i]),
                CheckState::Fail,
                expected,
                pair(p.kind, p.value),
            ));
        } else {
            checks.push(check(
                "facts_supported",
                Some(sides[i]),
                CheckState::Pass,
                facts.len().to_string(),
                facts.len().to_string(),
            ));
        }
    }

    for i in 0..2 {
        if need.is_none() {
            checks.push(check(
                "facts_complete",
                Some(sides[i]),
                CheckState::Missing,
                String::new(),
                String::new(),
            ));
            continue;
        }
        let offer = &offers[i].offer;
        let text = &job.quotes[i].text;
        let required: Vec<_> = offer
            .facts
            .iter()
            .filter(|f| !gap_line(offer, f.place.line))
            .collect();
        let missing = required.iter().find(|f| {
            !proposal.quotes[i].facts.iter().any(|p| {
                p.kind == f.kind
                    && p.value == f.value
                    && occurrences(text, &p.words).any(|r| contains(&r, &f.range))
            })
        });
        if let Some(f) = missing {
            checks.push(check(
                "facts_complete",
                Some(sides[i]),
                CheckState::Fail,
                pair(f.kind, f.value),
                String::new(),
            ));
        } else {
            checks.push(check(
                "facts_complete",
                Some(sides[i]),
                CheckState::Pass,
                required.len().to_string(),
                required.len().to_string(),
            ));
        }
    }

    let failed = checks.iter().any(|c| c.state == CheckState::Fail);
    if let Some(n) = &need {
        for (i, compared) in offers.iter_mut().enumerate() {
            let o = &compared.offer;
            if o.open.iter().any(|g| g.kind.blocks()) {
                continue;
            }
            if let (Some(size), Some(price)) = (o.pack_size, o.pack_price) {
                if size == 0 {
                    continue;
                }
                let packs = n.quantity.div_ceil(size);
                let figures = packs
                    .checked_mul(size)
                    .zip(packs.checked_mul(price.0))
                    .and_then(|(units, goods)| {
                        let total = match o.delivery {
                            Some(d) => Some(Rupiah(goods.checked_add(d.0)?)),
                            None => None,
                        };
                        Some(Figures {
                            packs,
                            units,
                            goods: Rupiah(goods),
                            total,
                        })
                    });
                if figures.is_none() {
                    let places = o
                        .facts
                        .iter()
                        .find(|f| f.kind == FactKind::PackPrice)
                        .or_else(|| o.facts.iter().find(|f| f.kind == FactKind::UnitPrice))
                        .map(|f| vec![f.place.clone()])
                        .unwrap_or_default();
                    compared.offer.open.push(OpenFact {
                        kind: OpenKind::AmountTooLarge,
                        side: Some(sides[i]),
                        places,
                    });
                }
                if !failed {
                    compared.figures = figures;
                }
            }
        }
    }

    for o in &offers {
        open.extend(o.offer.open.clone());
    }
    open.sort_by_key(|g| {
        let tier = if g.kind.blocks() {
            0
        } else if matches!(
            g.kind,
            OpenKind::DeliveryUnknown | OpenKind::ConflictingDelivery
        ) {
            1
        } else {
            2
        };
        (
            tier,
            match g.side {
                None => 0,
                Some(Side::First) => 1,
                Some(Side::Second) => 2,
            },
            g.kind,
        )
    });

    for (i, o) in offers.iter().enumerate() {
        if let (Some(n), Some(f), Some(size)) = (&need, &o.figures, o.offer.pack_size) {
            let pass = f.units >= n.quantity
                && f.units
                    .checked_sub(size)
                    .is_some_and(|prev| prev < n.quantity);
            checks.push(check(
                "whole_packs",
                Some(sides[i]),
                if pass {
                    CheckState::Pass
                } else {
                    CheckState::Fail
                },
                n.quantity.to_string(),
                f.units.to_string(),
            ));
        } else {
            checks.push(check(
                "whole_packs",
                Some(sides[i]),
                CheckState::Missing,
                need.as_ref()
                    .map_or_else(String::new, |n| n.quantity.to_string()),
                String::new(),
            ));
        }
    }

    checks.push(check(
        "nothing_open",
        None,
        if open.is_empty() {
            CheckState::Pass
        } else {
            CheckState::Missing
        },
        "0".into(),
        open.len().to_string(),
    ));

    let status = if checks.iter().any(|c| c.state == CheckState::Fail) {
        VerificationStatus::Rejected
    } else if checks.iter().any(|c| c.state == CheckState::Missing) {
        VerificationStatus::Incomplete
    } else {
        VerificationStatus::Checked {
            purpose: QUOTES_PURPOSE.into(),
        }
    };

    let outcome = if checks.iter().any(|c| c.state == CheckState::Fail)
        || need.is_none()
        || open.iter().any(|g| g.kind == OpenKind::SameQuote)
    {
        Outcome::Unknown
    } else if let (Some(a), Some(b)) = (&offers[0].figures, &offers[1].figures) {
        match (a.total, b.total) {
            (Some(x), Some(y)) if x.0 == y.0 => Outcome::Tie,
            (Some(x), Some(y)) if x.0 < y.0 => Outcome::Cheaper {
                side: Side::First,
                saving: Rupiah(y.0 - x.0),
            },
            (Some(x), Some(y)) => Outcome::Cheaper {
                side: Side::Second,
                saving: Rupiah(x.0 - y.0),
            },
            (Some(t), None) if t.0 >= b.goods.0 => Outcome::DependsOnDelivery {
                side: Side::Second,
                break_even: Rupiah(t.0 - b.goods.0),
            },
            (None, Some(t)) if t.0 >= a.goods.0 => Outcome::DependsOnDelivery {
                side: Side::First,
                break_even: Rupiah(t.0 - a.goods.0),
            },
            (Some(t), None) => Outcome::CheaperAtLeast {
                side: Side::First,
                at_least: Rupiah(b.goods.0 - t.0),
            },
            (None, Some(t)) => Outcome::CheaperAtLeast {
                side: Side::Second,
                at_least: Rupiah(a.goods.0 - t.0),
            },
            (None, None) => Outcome::Unknown,
        }
    } else {
        Outcome::Unknown
    };

    Comparison {
        need,
        offers,
        outcome,
        open,
        checks,
        status,
    }
}
