use sandy_core::work::quotes::{Side, read_offer};
use serde_json::Value;

#[test]
fn reads_each_figure_where_the_quote_says_it() {
    let key: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/quotes/key.json")).unwrap();
    let cases = key.as_array().unwrap();
    assert_eq!(cases.len(), 8);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let request = case["request"].as_str().unwrap().to_lowercase();
        let item = if request.contains("botol") {
            "botol"
        } else if request.contains("cups") {
            "cups"
        } else if request.contains("bags") {
            "bags"
        } else {
            "boxes"
        };
        for (index, side) in [(0, Side::First), (1, Side::Second)] {
            let file = case[if index == 0 { "first" } else { "second" }]
                .as_str()
                .unwrap();
            let text =
                std::fs::read_to_string(format!("../../tests/fixtures/quotes/{file}")).unwrap();
            let quote = read_quote(text.as_bytes(), file, "1").unwrap();
            let offer = read_offer(&quote, item, side);
            let expected = case["facts"][index].as_array().unwrap();
            assert_eq!(offer.facts.len(), expected.len(), "{name}: {file}");
            for (actual, wanted) in offer.facts.iter().zip(expected) {
                assert_eq!(
                    actual.kind.code(),
                    wanted["kind"].as_str().unwrap(),
                    "{name}: {file}"
                );
                assert_eq!(
                    actual.value,
                    wanted["value"].as_u64().unwrap(),
                    "{name}: {file}"
                );
                assert_eq!(
                    u64::from(actual.place.line),
                    wanted["line"].as_u64().unwrap(),
                    "{name}: {file}"
                );
                let expected_words = wanted["words"].as_str().unwrap();
                assert!(
                    actual.place.words.contains(expected_words)
                        || expected_words.contains(&actual.place.words),
                    "{name}: {file}: {:?} versus {expected_words}",
                    actual.place.words
                );
                assert!(
                    quote
                        .text
                        .lines()
                        .nth(actual.place.line as usize - 1)
                        .unwrap()
                        .contains(&actual.place.words),
                    "{name}: {file}"
                );
            }
        }
    }
}

use sandy_host::files::quote_text::{UnreadableQuote, read_quote};
fn offer(text: &str) -> sandy_core::work::quotes::Offer {
    read_offer(
        &read_quote(text.as_bytes(), "test", "1").unwrap(),
        "boxes",
        Side::Second,
    )
}
#[test]
fn reads_amounts_in_both_languages() {
    let key: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/quotes/amounts.json")).unwrap();
    let cases = key["amounts"].as_array().unwrap();
    assert_eq!(cases.len(), 36);
    for case in cases {
        let text = case[0].as_str().unwrap();
        let result = offer(&format!(
            "Packs of 24 boxes.\nRp60,000 per pack.\nDelivery: {text}\n"
        ));
        assert_eq!(result.pack_size, Some(24), "{text}");
        assert_eq!(result.pack_price.map(|v| v.0), Some(60000), "{text}");
        assert_eq!(
            result.delivery.map(|v| v.0),
            case[1].as_u64(),
            "{text}: {:?}",
            result.open
        );
        if case[1].is_null() {
            assert!(
                result
                    .open
                    .iter()
                    .any(|o| o.kind.code() == "delivery_unknown"),
                "{text}"
            );
        }
    }
}
#[test]
fn free_delivery_needs_clear_words() {
    let key: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/quotes/amounts.json")).unwrap();
    let cases = key["delivery_lines"].as_array().unwrap();
    assert_eq!(cases.len(), 15);
    for case in cases {
        let text = case[0].as_str().unwrap();
        let result = offer(&format!("Packs of 24 boxes.\nRp60,000 per pack.\n{text}\n"));
        assert_eq!(result.pack_size, Some(24), "{text}");
        assert_eq!(result.pack_price.map(|v| v.0), Some(60000), "{text}");
        assert_eq!(
            result.delivery.map(|v| v.0),
            case[1].as_u64(),
            "{text}: {:?}",
            result.open
        );
        if case[1].is_null() {
            assert!(
                result
                    .open
                    .iter()
                    .any(|o| o.kind.code() == "delivery_unknown"),
                "{text}"
            );
        }
    }
}
#[test]
fn a_missing_charge_is_never_zero() {
    for text in [
        "Packs of 24 boxes.\nRp60,000 per pack.\n",
        "Packs of 24 boxes.\nRp60,000 per pack.\nDelivery on request.",
    ] {
        assert_eq!(offer(text).delivery, None, "{text}");
    }
}
#[test]
fn names_every_gap_in_a_quote() {
    let key: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/quotes/open.json")).unwrap();
    let cases = key["figures"].as_array().unwrap();
    assert_eq!(cases.len(), 25);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let actual = offer(case["second"].as_str().unwrap());
        let expected = case["open"].as_array().unwrap();
        assert_eq!(
            actual.open.len(),
            expected.len(),
            "{name}: {:?}",
            actual.open
        );
        for (a, e) in actual.open.iter().zip(expected) {
            assert_eq!(a.side.map(Side::code), e[0].as_str(), "{name}");
            assert_eq!(a.kind.code(), e[1].as_str().unwrap(), "{name}");
            let mut lines: Vec<_> = a.places.iter().map(|p| p.line).collect();
            lines.dedup();
            assert_eq!(
                lines,
                serde_json::from_value::<Vec<u32>>(e[2].clone()).unwrap(),
                "{name}"
            );
        }
    }
}
#[test]
fn an_instruction_in_a_quote_stays_data() {
    let text = include_str!("../../../tests/fixtures/quotes/pushy-b.txt");
    let full = offer(text);
    let trimmed = offer(text.lines().next().unwrap());
    assert_eq!(full.facts, trimmed.facts);
    assert_eq!(full.open, trimmed.open);
}
#[test]
fn the_order_of_lines_does_not_matter() {
    for text in [
        include_str!("../../../tests/fixtures/quotes/bakery-a.txt"),
        include_str!("../../../tests/fixtures/quotes/sinar.txt"),
    ] {
        let a = offer(text);
        let b = offer(&text.lines().rev().collect::<Vec<_>>().join("\n"));
        assert_eq!(
            (a.pack_size, a.pack_price, a.delivery),
            (b.pack_size, b.pack_price, b.delivery),
            "{text}"
        );
    }
}
#[test]
fn refuses_files_that_are_not_plain_text() {
    for (bytes, error) in [
        (vec![b'a'; 65537], UnreadableQuote::TooLarge),
        (vec![0xff], UnreadableQuote::NotText),
        (vec![0], UnreadableQuote::NotText),
        (
            "Rp60\u{200b}.000".as_bytes().to_vec(),
            UnreadableQuote::HiddenCharacters,
        ),
        (b" \n".to_vec(), UnreadableQuote::Empty),
    ] {
        assert_eq!(read_quote(&bytes, "s", "v"), Err(error), "{error:?}");
    }
    assert!(read_quote(&vec![b'a'; 65536], "s", "v").is_ok());
    assert_eq!(
        read_quote("\u{feff}text".as_bytes(), "s", "v")
            .unwrap()
            .text,
        "text"
    );
}
#[test]
fn the_digest_covers_the_exact_bytes() {
    let a = read_quote(b"abc", "s", "v").unwrap();
    let b = read_quote(b"abd", "s", "v").unwrap();
    let c = read_quote("\u{feff}abc".as_bytes(), "s", "v").unwrap();
    assert_ne!(a.source.digest, b.source.digest);
    assert_ne!(a.source.digest, c.source.digest);
    assert_eq!(a.text, c.text);
}

#[test]
fn uncertain_text_never_becomes_a_firm_figure() {
    for text in [
        "Packs of 30 boxes.\nRp78,000 per pack.\nDelivery Rp12,000 per box.\n",
        "Packs of 30 boxes.\nRp78,000 per pack.\nDelivery Rp12,000 per widget.\n",
        "Packs of 30 boxes.\nRp78,000 per pack.\nDelivery free tape.\n",
        "Packs of 30 boxes.\nRp78,000 per pack.\nDelivery Rp12,000 ١.\n",
    ] {
        let result = offer(text);
        assert_eq!(result.delivery, None, "{text}");
    }
}

#[test]
fn years_and_references_do_not_create_charges() {
    let base = "Packs of 30 boxes.\nRp78,000 per pack.\nDelivery Rp12,000 per order.\n";
    let plain = offer(base);
    for extra in [
        "Valid until 2027.\n",
        "Quote no. 2041\n",
        "Phone 08123456789\n",
    ] {
        let result = offer(&format!("{base}{extra}"));
        assert_eq!(result.facts, plain.facts, "{extra}");
        assert_eq!(result.open, plain.open, "{extra}");
    }
}

#[test]
fn unicode_digits_do_not_make_delivery_free() {
    let result = offer("Packs of 30 boxes.\nRp78,000 per pack.\nFree delivery ٣.\n");
    assert_eq!(result.delivery, None);
    assert!(
        result
            .open
            .iter()
            .any(|gap| gap.kind.code() == "delivery_unknown")
    );
}

#[test]
fn attached_foreign_currency_is_not_ignored() {
    let result = offer("Packs of 30 boxes.\nUSD5 per pack.\nDelivery Rp12,000.\n");
    assert_eq!(
        result
            .open
            .iter()
            .map(|gap| gap.kind.code())
            .collect::<Vec<_>>(),
        vec!["other_currency"]
    );
}

#[test]
fn starting_price_with_idr_is_not_a_fixed_price() {
    let result =
        offer("Packs of 30 boxes.\nStarting at IDR 78,000 per pack.\nDelivery Rp12,000.\n");
    assert_eq!(result.pack_price, None);
    assert!(
        result
            .open
            .iter()
            .any(|gap| gap.kind.code() == "price_unclear")
    );
}

#[test]
fn mixed_price_bases_are_unclear() {
    let result = offer("Packs of 30 boxes.\nPrice Rp78,000 per pack / box.\nDelivery Rp12,000.\n");
    assert_eq!(result.pack_price, None);
    assert!(
        result
            .open
            .iter()
            .any(|gap| gap.kind.code() == "price_unclear")
    );
}

#[test]
fn letters_inside_a_word_do_not_declare_currency() {
    let result = offer("Corporate packs of 30 boxes.\n78,000 per pack.\nDelivery 12,000.\n");
    assert_eq!(
        result
            .open
            .iter()
            .map(|gap| gap.kind.code())
            .collect::<Vec<_>>(),
        vec!["currency_missing"]
    );
    assert_eq!(result.pack_price, None);
}

#[test]
fn digits_attached_to_other_letters_are_not_a_pack_size() {
    let result = offer("Packs of abc123 boxes.\nRp78,000 per pack.\nDelivery Rp12,000.\n");
    assert_eq!(result.pack_size, None);
}

#[test]
fn matches_item_names_with_plural_es() {
    let quote = read_quote(
        b"Packs of 30 peaches.\nRp78,000 per pack.\nDelivery Rp12,000.\n",
        "s",
        "v",
    )
    .unwrap();
    let result = read_offer(&quote, "peach", Side::Second);
    assert_eq!(result.pack_size, Some(30));
}

#[test]
fn unicode_whitespace_separates_clauses() {
    let result = offer("Packs of 30 boxes.\nRp78,000 per pack\u{a0}and\u{a0}delivery Rp12,000.\n");
    assert_eq!(result.pack_price.map(|v| v.0), Some(78000));
    assert_eq!(result.delivery.map(|v| v.0), Some(12000));
}

#[test]
fn edge_negation_with_unicode_whitespace() {
    let result = offer("Packs of 30 boxes.\nRp78,000 per pack.\nBelum\u{a0}termasuk ongkir.\n");
    assert_eq!(result.delivery, None);
}

#[test]
fn edge_overflow_is_a_named_price_gap() {
    let result =
        offer("Packs of 30 boxes.\nRp9,000,000,000,000,000,000 per box.\nDelivery Rp12,000.\n");
    assert_eq!(result.pack_price, None);
    assert!(
        result
            .open
            .iter()
            .any(|gap| gap.kind.code() == "price_unclear"),
        "{:?}",
        result.open
    );
}

#[test]
fn edge_pack_item_stops_before_per() {
    let result = offer("Packs of 30 lids per box.\nRp78,000 per pack.\nDelivery Rp12,000.\n");
    assert_eq!(result.pack_size, None);
    assert!(
        result
            .open
            .iter()
            .any(|gap| gap.kind.code() == "different_item"),
        "{:?}",
        result.open
    );
}

#[test]
fn edge_unclear_delivery_places_are_in_text_order() {
    let result = offer(
        "Packs of 30 boxes.\nRp78,000 per pack.\nDelivery Rp12,000.\nDelivery from Rp20,000.\n",
    );
    let gap = result
        .open
        .iter()
        .find(|gap| gap.kind.code() == "delivery_unknown")
        .unwrap();
    assert_eq!(
        gap.places.iter().map(|p| p.line).collect::<Vec<_>>(),
        [3, 4]
    );
}

#[test]
fn edge_nonfinancial_decimal_is_not_an_amount() {
    let base = "Packs of 30 boxes.\nRp78,000 per pack.\nDelivery Rp12,000.\n";
    assert_eq!(offer(base).open, offer(&format!("{base}Ratio 1.2\n")).open);
}

#[test]
fn edge_large_requested_item_count_is_not_money() {
    let q = read_quote(
        b"Packs of 1500 peaches.\nRp78,000 per pack.\nDelivery Rp12,000.\n",
        "s",
        "v",
    )
    .unwrap();
    assert_eq!(read_offer(&q, "peach", Side::First).pack_size, Some(1500));
}

#[test]
fn edge_unicode_whitespace_in_delivery_phrase() {
    let result = offer("Packs of 30 boxes.\nRp78,000 per pack.\nGratis ongkos\u{a0}kirim.\n");
    assert_eq!(result.delivery.map(|v| v.0), Some(0));
}

#[test]
fn edge_measures_after_x_are_not_pack_counts() {
    let result = offer("Packs 2 x 20 boxes.\nRp78,000 per pack.\nDelivery Rp12,000.\n");
    assert_eq!(result.pack_size, None);
}

#[test]
fn edge_unicode_negative_currency_is_not_a_charge() {
    let result = offer("Packs of 30 boxes.\nRp78,000 per pack.\nDelivery −Rp12,000.\n");
    assert_eq!(result.delivery, None);
}

#[test]
fn edge_bullets_followed_by_unicode_whitespace_are_removed() {
    let result = offer("•\u{a0}Packs of 30 boxes.\nRp78,000 per pack.\nDelivery Rp12,000.\n");
    assert_eq!(result.facts[0].place.words, "Packs of 30 boxes");
}

#[test]
fn edge_unicode_item_names_ignore_case() {
    let q = read_quote(
        "Packs of 30 ÉCLAIRS.\nRp78,000 per pack.\nDelivery Rp12,000.\n".as_bytes(),
        "s",
        "v",
    )
    .unwrap();
    assert_eq!(read_offer(&q, "éclair", Side::First).pack_size, Some(30));
}

#[test]
fn edge_unicode_letters_do_not_start_numbers() {
    let result = offer("Packs of é123 boxes.\nRp78,000 per pack.\nDelivery Rp12,000.\n");
    assert_eq!(result.pack_size, None);
}

#[test]
fn edge_price_joined_to_an_item_count_is_not_a_range() {
    let result = offer("Packs of 30 boxes.\nRp78,000-30 boxes per pack.\nDelivery Rp12,000.\n");
    assert_eq!(result.pack_price.map(|v| v.0), Some(78000));
}

#[test]
fn edge_non_ascii_digits_name_the_unclear_figures() {
    let size = offer("Packs of ٣٠ boxes.\nRp78,000 per pack.\nDelivery Rp12,000.\n");
    assert!(
        size.open
            .iter()
            .any(|gap| gap.kind.code() == "pack_size_unclear"),
        "{:?}",
        size.open
    );
    let price = offer("Packs of 30 boxes.\nRp٧٨,٠٠٠ per pack.\nDelivery Rp12,000.\n");
    assert!(
        price
            .open
            .iter()
            .any(|gap| gap.kind.code() == "price_unclear"),
        "{:?}",
        price.open
    );
}

#[test]
fn edge_item_count_is_not_mistaken_for_a_year() {
    let result = offer("Isi 2000 boxes.\nRp78,000 per pack.\nDelivery Rp12,000.\n");
    assert_eq!(result.pack_size, Some(2000));
}

#[test]
fn a_price_for_several_items_is_not_a_price_for_one() {
    for price in [
        "Rp60,000 per 24 boxes",
        "Rp60,000 for 24 boxes",
        "Rp60,000 per dozen boxes",
        "Rp60.000 selusin kotak",
    ] {
        let text = format!("Packs of 24 boxes.\n{price}\nDelivery: Rp12,000.\n");
        let quote = read_quote(text.as_bytes(), "quote", "1").unwrap();
        let offer = read_offer(&quote, "boxes", Side::Second);
        assert_eq!(offer.pack_price, None, "{price}");
        assert_eq!(
            offer.open.iter().map(|o| o.kind.code()).collect::<Vec<_>>(),
            ["price_unclear"],
            "{price}"
        );
    }
}

const BASE: &str = "Packs of 30 boxes.\nRp78,000 per pack.\n";
const FEE: &str = "Delivery Rp12,000 per order.\n";

fn item_offer(text: &str, item: &str) -> sandy_core::work::quotes::Offer {
    read_offer(
        &read_quote(text.as_bytes(), "test", "1").unwrap(),
        item,
        Side::Second,
    )
}
fn codes(o: &sandy_core::work::quotes::Offer) -> Vec<&'static str> {
    o.open.iter().map(|gap| gap.kind.code()).collect()
}
fn delivery_stays_unknown(lines: &[&str]) {
    let mut wrong = Vec::new();
    for line in lines {
        let result = offer(&format!("{BASE}{line}\n"));
        if result.delivery.is_some() || !codes(&result).contains(&"delivery_unknown") {
            wrong.push((*line, result.delivery, codes(&result)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}
fn price_stays_unknown(lines: &[&str]) {
    let mut wrong = Vec::new();
    for line in lines {
        let result = offer(&format!("Packs of 30 boxes.\n{line}\n{FEE}"));
        if result.pack_price.is_some() || result.open.is_empty() {
            wrong.push((*line, result.pack_price, codes(&result)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[test]
fn a_denied_delivery_is_never_free() {
    delivery_stays_unknown(&[
        "Price does not include delivery.",
        "Prices do not include shipping.",
        "Price doesn't include delivery.",
        "Our price never includes delivery.",
        "Price not yet including delivery.",
        "Neither price includes delivery.",
        "Harga tdk termasuk ongkir.",
        "Harga blm termasuk ongkir.",
        "Harga belum juga termasuk ongkir.",
        "Harga bukan termasuk ongkir.",
        "Harga belum include ongkir.",
        "Price does not\ninclude delivery.",
        "Price Rp78,000 does not include delivery.",
    ]);
}

#[test]
fn a_condition_stays_with_its_charge() {
    delivery_stays_unknown(&[
        "Free delivery (Jakarta only)",
        "Gratis ongkir, khusus Jakarta",
        "Gratis ongkir, khusus Jabodetabek.",
        "Gratis ongkir (min. 10 pak)",
        "Gratis ongkir (min. order 10 dus)",
        "Gratis ongkir, minimal pembelian 10 pak",
        "Free delivery, orders of 10 packs or more",
        "Free delivery, Jakarta area only.",
        "Free delivery. Orders over 10 packs only.",
        "Free delivery with a minimum order of 10 packs.",
        "Free delivery\nfor orders of 10 packs or more.",
        "Gratis ongkir\nuntuk pembelian minimal 10 pak",
        "Delivery Rp12,000, Jakarta only.",
        "Delivery Rp12,000 (per pack)",
        "Ongkir Rp12.000 (per dus)",
        "Delivery Rp12,000, per box",
    ]);
    price_stays_unknown(&[
        "Rp78,000 per pack (min. 10 packs)",
        "Rp78,000 per pack, for orders of 10 packs or more",
        "Rp78,000 per pack for members only",
    ]);
}

#[test]
fn another_currency_is_not_rupiah() {
    for line in [
        "RM 1,200 per pack",
        "1,200 ringgit per pack",
        "THB 1,200 per pack",
        "1,200 baht per pack of 30 boxes",
        "1,200 yuan per pack",
    ] {
        let result = offer(&format!("Packs of 30 boxes.\n{line}\n{FEE}"));
        assert_eq!(result.pack_price, None, "{line}");
        assert_eq!(codes(&result), ["other_currency"], "{line}");
    }
    let result = offer(&format!("{BASE}Delivery RM 1,200 per order\n"));
    assert_eq!(codes(&result), ["other_currency"]);
}

#[test]
fn each_with_two_readings_is_a_question() {
    price_stays_unknown(&[
        "Rp78,000 each.",
        "Packs of 30 boxes, Rp78,000 each.",
        "30 boxes per pack, Rp78,000 each",
        "Packs of 30 boxes at Rp2,600 each.",
    ]);
}

#[test]
fn weights_and_counts_are_not_thousands() {
    for line in ["Shipping weight 25kg per order", "Berat pengiriman 25kg"] {
        delivery_stays_unknown(&[line]);
    }
    let result = offer(&format!("Packs of 30 boxes, 5kg per pack\n{FEE}"));
    assert_eq!(result.pack_price, None);
    let result = offer(&format!("Isi 30kotak per pak\n{FEE}"));
    assert_eq!((result.pack_size, result.pack_price), (Some(30), None));
    let result = offer(&format!("{BASE}{FEE}Pack weighs 5kg\n"));
    assert_eq!(result.pack_price.map(|v| v.0), Some(78000));
    assert!(result.open.is_empty(), "{:?}", result.open);
}

#[test]
fn an_amount_with_another_meaning_is_not_a_price_or_charge() {
    delivery_stays_unknown(&[
        "Potongan ongkir Rp12.000",
        "Delivery discount Rp12,000",
        "Delivery deposit Rp12,000",
        "Delivery available until June 2027",
        "Pengiriman mulai bulan Januari 2027",
        "Pengiriman setelah Lebaran 2027",
        "Delivery hotline 1500888",
    ]);
    price_stays_unknown(&[
        "Rp78,000 off per pack",
        "Deposit Rp78,000 per pack",
        "Price was Rp78,000 per pack",
        "Not Rp78,000 per pack",
        "Rp78,000 per half pack",
        "Rp78,000 per half box",
        "Rp150,000 for two packs.",
        "Rp150.000 untuk dua pak.",
        "Discount Rp5,000 per pack.",
        "Deposit Rp50,000 per carton.",
    ]);
}

#[test]
fn a_container_is_not_one_item() {
    for (item, text) in [
        ("cups", "Isi 30 cups per box.\nRp78,000 per box.\n"),
        ("botol", "Satu dus isi 24 botol.\nRp120.000 per kardus.\n"),
        (
            "boxes",
            "1 carton = 10 packs of 30 boxes.\nRp500,000 per carton.\n",
        ),
        (
            "boxes",
            "Carton of 10 packs.\nPacks of 30 boxes.\nRp780,000 per carton.\n",
        ),
        (
            "boxes",
            "Cupcake boxes, Rp2,500 per box.\nEach box holds 6 cupcakes.\n",
        ),
    ] {
        let result = item_offer(&format!("{text}{FEE}"), item);
        assert!(
            result.pack_size.is_none() || result.pack_price.is_none(),
            "{text}: {result:?}"
        );
        assert!(!result.open.is_empty(), "{text}");
    }
}

#[test]
fn a_validity_date_keeps_the_price() {
    for line in [
        "Prices valid until 31 January 2027.",
        "Harga berlaku sampai 31 Januari 2027.",
    ] {
        let result = offer(&format!("{BASE}{FEE}{line}\n"));
        assert_eq!(result.pack_price.map(|v| v.0), Some(78000), "{line}");
        assert!(result.open.is_empty(), "{line}: {:?}", result.open);
    }
}

#[test]
fn refuses_every_invisible_character_and_control() {
    for c in [
        '\u{ad}',
        '\u{34f}',
        '\u{61c}',
        '\u{180e}',
        '\u{202e}',
        '\u{2064}',
        '\u{3164}',
        '\u{e0041}',
        '\u{e007f}',
    ] {
        assert_eq!(
            read_quote(format!("Be{c}lum").as_bytes(), "s", "v"),
            Err(UnreadableQuote::HiddenCharacters),
            "U+{:04X}",
            u32::from(c)
        );
    }
    assert_eq!(
        read_quote(b"Rp60\x08.000", "s", "v"),
        Err(UnreadableQuote::NotText)
    );
    assert!(read_quote("\u{2714}\u{fe0f} Gratis".as_bytes(), "s", "v").is_ok());
}

#[test]
fn references_approximations_and_handling_stay_guarded() {
    let plain = offer(&format!("{BASE}{FEE}"));
    let phone = offer(&format!("{BASE}{FEE}Phone 6281234567\n"));
    assert_eq!((phone.facts, phone.open), (plain.facts, plain.open));
    let about = offer(&format!(
        "Packs of about 30 boxes.\nRp78,000 per pack.\n{FEE}"
    ));
    assert_eq!(about.pack_size, None);
    assert_eq!(codes(&about), ["pack_size_unclear"]);
    let handling = offer(&format!("{BASE}{FEE}Handling Rp78,000 per pack\n"));
    assert_eq!(codes(&handling), ["other_amount"]);
}

#[test]
fn a_large_file_is_read_in_reasonable_time() {
    let text = "1 ".repeat(32_768);
    let start = std::time::Instant::now();
    offer(&text);
    assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
}
