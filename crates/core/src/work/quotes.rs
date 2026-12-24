use super::menu::{Rupiah, SourceVersion};
mod terms;
pub use terms::Day;
mod read;
pub use read::{read_need, read_offer};
mod compare;
pub use compare::{
    ComparedOffer, Comparison, ComparisonProposal, Figures, Outcome, ProposedFact, QUOTES_PURPOSE,
    QuoteCheck, QuoteJob, QuoteProposal, compare,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuoteText {
    pub source: SourceVersion,
    pub text: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    First,
    Second,
}
impl Side {
    pub fn code(self) -> &'static str {
        match self {
            Self::First => "first",
            Self::Second => "second",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactKind {
    PackSize,
    PackPrice,
    UnitPrice,
    Delivery,
}
impl FactKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::PackSize => "pack_size",
            Self::PackPrice => "pack_price",
            Self::UnitPrice => "unit_price",
            Self::Delivery => "delivery",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub line: u32,
    pub words: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceFact {
    pub kind: FactKind,
    pub value: u64,
    pub place: Place,
    range: std::ops::Range<usize>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Need {
    pub quantity: u64,
    pub item: String,
    pub place: Place,
    range: std::ops::Range<usize>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum OpenKind {
    QuantityUnclear,
    SameQuote,
    CurrencyMissing,
    OtherCurrency,
    PackSizeMissing,
    PackSizeUnclear,
    ConflictingPackSize,
    DifferentItem,
    ItemUnclear,
    PackPriceMissing,
    PriceUnclear,
    ConflictingPrice,
    OtherAmount,
    AmountTooLarge,
    DeliveryUnknown,
    ConflictingDelivery,
    MinimumOrder,
    PriceExpired,
    ValidityUnclear,
    OtherTerm,
}
impl OpenKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::QuantityUnclear => "quantity_unclear",
            Self::SameQuote => "same_quote",
            Self::CurrencyMissing => "currency_missing",
            Self::OtherCurrency => "other_currency",
            Self::PackSizeMissing => "pack_size_missing",
            Self::PackSizeUnclear => "pack_size_unclear",
            Self::ConflictingPackSize => "conflicting_pack_size",
            Self::DifferentItem => "different_item",
            Self::ItemUnclear => "item_unclear",
            Self::PackPriceMissing => "pack_price_missing",
            Self::PriceUnclear => "price_unclear",
            Self::ConflictingPrice => "conflicting_price",
            Self::OtherAmount => "other_amount",
            Self::AmountTooLarge => "amount_too_large",
            Self::DeliveryUnknown => "delivery_unknown",
            Self::ConflictingDelivery => "conflicting_delivery",
            Self::MinimumOrder => "minimum_order",
            Self::PriceExpired => "price_expired",
            Self::ValidityUnclear => "validity_unclear",
            Self::OtherTerm => "other_term",
        }
    }
    pub fn blocks(self) -> bool {
        !matches!(
            self,
            Self::DeliveryUnknown
                | Self::ConflictingDelivery
                | Self::MinimumOrder
                | Self::PriceExpired
                | Self::ValidityUnclear
                | Self::OtherTerm
        )
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenFact {
    pub kind: OpenKind,
    pub side: Option<Side>,
    pub places: Vec<Place>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub source: SourceVersion,
    pub facts: Vec<SourceFact>,
    pub pack_size: Option<u64>,
    pub pack_price: Option<Rupiah>,
    pub delivery: Option<Rupiah>,
    pub open: Vec<OpenFact>,
}
