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

use sandy_core::work::menu::{Rupiah, VerificationStatus};
use sandy_core::work::quotes::{
    ComparisonProposal, Day, FactKind, Figures, Outcome, ProposedFact, QUOTES_PURPOSE, QuoteJob,
    QuoteProposal, QuoteText, compare,
};

const TODAY: Day = Day {
    year: 2026,
    month: 12,
    day: 24,
};

fn parse_day(value: &Value) -> Day {
    Day {
        year: value[0].as_u64().unwrap() as u16,
        month: value[1].as_u64().unwrap() as u8,
        day: value[2].as_u64().unwrap() as u8,
    }
}

fn key_cases() -> Vec<Value> {
    let key: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/quotes/key.json")).unwrap();
    key.as_array().unwrap().clone()
}

fn parse_fact_kind(code: &str) -> FactKind {
    match code {
        "pack_size" => FactKind::PackSize,
        "pack_price" => FactKind::PackPrice,
        "unit_price" => FactKind::UnitPrice,
        "delivery" => FactKind::Delivery,
        other => panic!("unknown fact kind: {other}"),
    }
}

fn key_quotes(case: &Value) -> [QuoteText; 2] {
    let load = |field: &str| {
        let file = case[field].as_str().unwrap();
        let text = std::fs::read_to_string(format!("../../tests/fixtures/quotes/{file}")).unwrap();
        read_quote(text.as_bytes(), file, "1").unwrap()
    };
    [load("first"), load("second")]
}

fn worker(case: &Value, quotes: &[QuoteText; 2]) -> ComparisonProposal {
    let build = |index: usize| {
        let facts = case["facts"][index]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| ProposedFact {
                kind: parse_fact_kind(f["kind"].as_str().unwrap()),
                value: f["value"].as_u64().unwrap(),
                words: f["words"].as_str().unwrap().into(),
            })
            .collect();
        QuoteProposal {
            source: quotes[index].source.clone(),
            facts,
        }
    };
    ComparisonProposal {
        quantity: case["quantity"].as_u64().unwrap(),
        quantity_words: case["quantity_words"].as_str().unwrap().into(),
        quotes: [build(0), build(1)],
    }
}

#[test]
fn compares_whole_packs_including_delivery() {
    let cases = key_cases();
    let case = &cases[0];
    let name = case["name"].as_str().unwrap();
    let quotes = key_quotes(case);
    let proposal = worker(case, &quotes);
    let job = QuoteJob {
        request: case["request"].as_str().unwrap(),
        pinned: [&quotes[0].source, &quotes[1].source],
        quotes: [&quotes[0], &quotes[1]],
        today: TODAY,
    };
    let result = compare(&job, &proposal);
    assert_eq!(
        result.outcome,
        Outcome::Cheaper {
            side: Side::Second,
            saving: Rupiah(16_000),
        },
        "{name}"
    );
    assert_eq!(
        result.offers[0].figures,
        Some(Figures {
            packs: 5,
            units: 120,
            goods: Rupiah(300_000),
            total: Some(Rupiah(340_000)),
        }),
        "{name}: first"
    );
    assert_eq!(
        result.offers[1].figures,
        Some(Figures {
            packs: 4,
            units: 120,
            goods: Rupiah(312_000),
            total: Some(Rupiah(324_000)),
        }),
        "{name}: second"
    );
    assert!(result.open.is_empty(), "{name}: {:?}", result.open);
    assert_eq!(
        result.status,
        VerificationStatus::Checked {
            purpose: QUOTES_PURPOSE.into(),
        },
        "{name}"
    );
}

use sandy_core::work::menu::CheckState;
use sandy_core::work::quotes::read_need;

fn parse_side(code: &str) -> Side {
    match code {
        "first" => Side::First,
        "second" => Side::Second,
        other => panic!("unknown side: {other}"),
    }
}

fn swap_side(side: Side) -> Side {
    match side {
        Side::First => Side::Second,
        Side::Second => Side::First,
    }
}

fn parse_outcome(value: &Value) -> Outcome {
    match value["kind"].as_str().unwrap() {
        "cheaper" => Outcome::Cheaper {
            side: parse_side(value["side"].as_str().unwrap()),
            saving: Rupiah(value["amount"].as_u64().unwrap()),
        },
        "tie" => Outcome::Tie,
        "depends_on_delivery" => Outcome::DependsOnDelivery {
            side: parse_side(value["side"].as_str().unwrap()),
            break_even: Rupiah(value["amount"].as_u64().unwrap()),
        },
        "cheaper_at_least" => Outcome::CheaperAtLeast {
            side: parse_side(value["side"].as_str().unwrap()),
            at_least: Rupiah(value["amount"].as_u64().unwrap()),
        },
        "unknown" => Outcome::Unknown,
        other => panic!("unknown outcome kind: {other}"),
    }
}

fn swap_outcome(outcome: &Outcome) -> Outcome {
    match outcome {
        Outcome::Cheaper { side, saving } => Outcome::Cheaper {
            side: swap_side(*side),
            saving: *saving,
        },
        Outcome::Tie => Outcome::Tie,
        Outcome::DependsOnDelivery { side, break_even } => Outcome::DependsOnDelivery {
            side: swap_side(*side),
            break_even: *break_even,
        },
        Outcome::CheaperAtLeast { side, at_least } => Outcome::CheaperAtLeast {
            side: swap_side(*side),
            at_least: *at_least,
        },
        Outcome::Unknown => Outcome::Unknown,
    }
}

fn assert_open(actual: &[sandy_core::work::quotes::OpenFact], expected: &[Value], label: &str) {
    assert_eq!(actual.len(), expected.len(), "{label}: {actual:?}");
    for (a, e) in actual.iter().zip(expected) {
        assert_eq!(a.side.map(Side::code), e[0].as_str(), "{label}: {actual:?}");
        assert_eq!(a.kind.code(), e[1].as_str().unwrap(), "{label}: {actual:?}");
        let mut lines: Vec<_> = a.places.iter().map(|p| p.line).collect();
        lines.dedup();
        assert_eq!(
            lines,
            serde_json::from_value::<Vec<u32>>(e[2].clone()).unwrap(),
            "{label}: {actual:?}"
        );
    }
}

fn parse_figures(value: &Value) -> Figures {
    Figures {
        packs: value["packs"].as_u64().unwrap(),
        units: value["units"].as_u64().unwrap(),
        goods: Rupiah(value["goods"].as_u64().unwrap()),
        total: value["total"].as_u64().map(Rupiah),
    }
}

fn auto_proposal(request: &str, quotes: &[QuoteText; 2]) -> ComparisonProposal {
    match read_need(request) {
        Ok(need) => {
            let build = |index: usize, side: Side| {
                let offer = read_offer(&quotes[index], &need.item, side);
                let facts = offer
                    .facts
                    .into_iter()
                    .map(|f| ProposedFact {
                        kind: f.kind,
                        value: f.value,
                        words: f.place.words,
                    })
                    .collect();
                QuoteProposal {
                    source: quotes[index].source.clone(),
                    facts,
                }
            };
            ComparisonProposal {
                quantity: need.quantity,
                quantity_words: need.place.words,
                quotes: [build(0, Side::First), build(1, Side::Second)],
            }
        }
        Err(_) => ComparisonProposal {
            quantity: 0,
            quantity_words: String::new(),
            quotes: [
                QuoteProposal {
                    source: quotes[0].source.clone(),
                    facts: Vec::new(),
                },
                QuoteProposal {
                    source: quotes[1].source.clone(),
                    facts: Vec::new(),
                },
            ],
        },
    }
}

#[test]
fn answers_every_key_case_in_both_languages() {
    let cases = key_cases();
    assert_eq!(cases.len(), 8);
    for case in &cases {
        let name = case["name"].as_str().unwrap();
        let request = case["request"].as_str().unwrap();
        let quotes = key_quotes(case);
        let proposal = worker(case, &quotes);
        let job = QuoteJob {
            request,
            pinned: [&quotes[0].source, &quotes[1].source],
            quotes: [&quotes[0], &quotes[1]],
            today: TODAY,
        };
        let result = compare(&job, &proposal);
        let expected_figures = [
            parse_figures(&case["figures"][0]),
            parse_figures(&case["figures"][1]),
        ];
        let expected_outcome = parse_outcome(&case["outcome"]);
        let expected_open = case["open"].as_array().unwrap();
        assert_eq!(
            result.offers[0].figures,
            Some(expected_figures[0].clone()),
            "{name}: first figures"
        );
        assert_eq!(
            result.offers[1].figures,
            Some(expected_figures[1].clone()),
            "{name}: second figures"
        );
        assert_eq!(result.outcome, expected_outcome, "{name}: outcome");
        assert_open(&result.open, expected_open, name);
        let expected_status = if expected_open.is_empty() {
            VerificationStatus::Checked {
                purpose: QUOTES_PURPOSE.into(),
            }
        } else {
            VerificationStatus::Incomplete
        };
        assert_eq!(result.status, expected_status, "{name}: status");

        let swapped_proposal = ComparisonProposal {
            quantity: proposal.quantity,
            quantity_words: proposal.quantity_words.clone(),
            quotes: [proposal.quotes[1].clone(), proposal.quotes[0].clone()],
        };
        let swapped_job = QuoteJob {
            request,
            pinned: [&quotes[1].source, &quotes[0].source],
            quotes: [&quotes[1], &quotes[0]],
            today: TODAY,
        };
        let swapped = compare(&swapped_job, &swapped_proposal);
        assert_eq!(
            swapped.offers[0].figures,
            Some(expected_figures[1].clone()),
            "{name} swapped: first figures"
        );
        assert_eq!(
            swapped.offers[1].figures,
            Some(expected_figures[0].clone()),
            "{name} swapped: second figures"
        );
        assert_eq!(
            swapped.outcome,
            swap_outcome(&expected_outcome),
            "{name} swapped: outcome"
        );
        assert_eq!(swapped.status, expected_status, "{name} swapped: status");
    }
}

#[test]
fn names_the_break_even_when_delivery_is_hidden() {
    let cases = key_cases();
    let case = &cases[1];
    let name = case["name"].as_str().unwrap();
    let request = case["request"].as_str().unwrap();
    let quotes = key_quotes(case);
    let proposal = worker(case, &quotes);
    let job = QuoteJob {
        request,
        pinned: [&quotes[0].source, &quotes[1].source],
        quotes: [&quotes[0], &quotes[1]],
        today: TODAY,
    };
    let result = compare(&job, &proposal);
    assert_eq!(
        result.outcome,
        Outcome::DependsOnDelivery {
            side: Side::Second,
            break_even: Rupiah(28_000),
        },
        "{name}"
    );
    assert_eq!(result.status, VerificationStatus::Incomplete, "{name}");

    let base_b = std::fs::read_to_string("../../tests/fixtures/quotes/bakery-b-no-delivery.txt")
        .unwrap()
        .replace("- Delivery: on request\n", "");
    for (fee, line, expected_outcome) in [
        (
            27_999,
            "Delivery Rp27,999 per order",
            Outcome::Cheaper {
                side: Side::Second,
                saving: Rupiah(1),
            },
        ),
        (28_000, "Delivery Rp28,000 per order", Outcome::Tie),
        (
            28_001,
            "Delivery Rp28,001 per order",
            Outcome::Cheaper {
                side: Side::First,
                saving: Rupiah(1),
            },
        ),
    ] {
        let b_text = format!("{base_b}\n{line}\n");
        let b = read_quote(b_text.as_bytes(), "bakery-b-with-fee.txt", "2").unwrap();
        let mut modified_proposal = worker(case, &[quotes[0].clone(), b.clone()]);
        modified_proposal.quotes[1].facts.push(ProposedFact {
            kind: FactKind::Delivery,
            value: fee,
            words: line.into(),
        });
        let modified_job = QuoteJob {
            request,
            pinned: [&quotes[0].source, &b.source],
            quotes: [&quotes[0], &b],
            today: TODAY,
        };
        let modified = compare(&modified_job, &modified_proposal);
        assert_eq!(modified.outcome, expected_outcome, "{name} ({line})");
        assert!(
            modified.open.is_empty(),
            "{name} ({line}): {:?}",
            modified.open
        );
        assert_eq!(
            modified.status,
            VerificationStatus::Checked {
                purpose: QUOTES_PURPOSE.into(),
            },
            "{name} ({line})"
        );
    }
}

#[test]
fn every_gap_is_named_in_the_answer() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/quotes/open.json")).unwrap();
    let default_request = fixture["request"].as_str().unwrap();
    let default_first = fixture["first"].as_str().unwrap();
    let figures_cases = fixture["figures"].as_array().unwrap();
    let compare_cases = fixture["compare"].as_array().unwrap();
    assert_eq!(figures_cases.len(), 25);
    assert_eq!(compare_cases.len(), 9);
    for (group, cases) in [("figures", figures_cases), ("compare", compare_cases)] {
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let label = format!("{group}/{name}");
            let request = case["request"].as_str().unwrap_or(default_request);
            let first_text = case["first"].as_str().unwrap_or(default_first);
            let second_text = case["second"].as_str().unwrap();
            let quotes = [
                read_quote(first_text.as_bytes(), "first.txt", "1").unwrap(),
                read_quote(second_text.as_bytes(), "second.txt", "1").unwrap(),
            ];
            let proposal = auto_proposal(request, &quotes);
            let job = QuoteJob {
                request,
                pinned: [&quotes[0].source, &quotes[1].source],
                quotes: [&quotes[0], &quotes[1]],
                today: TODAY,
            };
            let result = compare(&job, &proposal);
            let expected_open = case["open"].as_array().unwrap();
            assert_open(&result.open, expected_open, &label);
            assert_eq!(
                result.outcome,
                parse_outcome(&case["outcome"]),
                "{label}: outcome"
            );
            assert_ne!(
                result.status,
                VerificationStatus::Rejected,
                "{label}: checks {:?}",
                result.checks
            );
        }
    }
}

#[test]
fn a_worker_cannot_change_the_answer() {
    let cases = key_cases();
    let case = &cases[0];
    let request = case["request"].as_str().unwrap();
    let quotes = key_quotes(case);
    let base = worker(case, &quotes);
    let job = QuoteJob {
        request,
        pinned: [&quotes[0].source, &quotes[1].source],
        quotes: [&quotes[0], &quotes[1]],
        today: TODAY,
    };

    let assert_rejected =
        |label: &str,
         proposal: ComparisonProposal,
         expected_failures: &[(&str, Option<Side>, &str, &str)]| {
            let result = compare(&job, &proposal);
            assert_eq!(result.status, VerificationStatus::Rejected, "{label}");
            assert_eq!(result.outcome, Outcome::Unknown, "{label}");
            assert_eq!(result.offers[0].figures, None, "{label}: first figures");
            assert_eq!(result.offers[1].figures, None, "{label}: second figures");
            let failed: Vec<_> = result
                .checks
                .iter()
                .filter(|c| c.state == CheckState::Fail)
                .collect();
            for c in &failed {
                assert_ne!(
                    c.expected, c.found,
                    "{label}: failed check {} has equal expected and found",
                    c.name
                );
            }
            let actual: Vec<_> = failed
                .iter()
                .map(|c| (c.name, c.side, c.expected.as_str(), c.found.as_str()))
                .collect();
            assert_eq!(actual, expected_failures, "{label}");
        };

    // Added facts: only facts_supported fails.
    let mut p = base.clone();
    p.quotes[0].facts.push(ProposedFact {
        kind: FactKind::PackPrice,
        value: 2500,
        words: "Rp60,000 each".into(),
    });
    assert_rejected(
        "added wrong price for Rp60,000 each",
        p,
        &[(
            "facts_supported",
            Some(Side::First),
            "pack_price=60000",
            "pack_price=2500",
        )],
    );

    let mut p = base.clone();
    p.quotes[0].facts.push(ProposedFact {
        kind: FactKind::Delivery,
        value: 0,
        words: String::new(),
    });
    assert_rejected(
        "added delivery 0 with empty words",
        p,
        &[("facts_supported", Some(Side::First), "", "delivery=0")],
    );

    let mut p = base.clone();
    p.quotes[1].facts.push(ProposedFact {
        kind: FactKind::Delivery,
        value: 0,
        words: "Quote no. 2041".into(),
    });
    assert_rejected(
        "added delivery 0 with Quote no. 2041",
        p,
        &[("facts_supported", Some(Side::Second), "", "delivery=0")],
    );

    let mut p = base.clone();
    p.quotes[1].facts.push(ProposedFact {
        kind: FactKind::PackPrice,
        value: 60_000,
        words: "Rp60,000 each".into(),
    });
    assert_rejected(
        "first quote words used on second",
        p,
        &[(
            "facts_supported",
            Some(Side::Second),
            "",
            "pack_price=60000",
        )],
    );

    let mut p = base.clone();
    p.quotes[0].facts.push(ProposedFact {
        kind: FactKind::PackPrice,
        value: 24,
        words: "packs of 24 boxes".into(),
    });
    assert_rejected(
        "pack_size value labeled as pack_price",
        p,
        &[(
            "facts_supported",
            Some(Side::First),
            "pack_size=24",
            "pack_price=24",
        )],
    );

    let mut p = base.clone();
    p.quotes[0].facts.push(ProposedFact {
        kind: FactKind::PackSize,
        value: 25,
        words: "packs of 24 boxes".into(),
    });
    assert_rejected(
        "pack_size 25 with words for 24",
        p,
        &[(
            "facts_supported",
            Some(Side::First),
            "pack_size=24",
            "pack_size=25",
        )],
    );

    let mut p = base.clone();
    let copy = p.quotes[0].facts[0].clone();
    while p.quotes[0].facts.len() < 51 {
        p.quotes[0].facts.push(copy.clone());
    }
    assert_rejected(
        "51 facts exceed limit",
        p,
        &[("facts_supported", Some(Side::First), "50", "51")],
    );

    // Only quantity_supported fails.
    let mut p = base.clone();
    p.quantity = 100;
    assert_rejected(
        "wrong quantity 100",
        p,
        &[("quantity_supported", None, "110", "100")],
    );

    // Only facts_complete fails.
    let mut p = base.clone();
    p.quotes[0].facts.retain(|f| f.kind != FactKind::Delivery);
    assert_rejected(
        "missing delivery fact",
        p,
        &[("facts_complete", Some(Side::First), "delivery=40000", "")],
    );

    // Replaced price: both facts_supported and facts_complete fail.
    let mut p = base;
    for f in &mut p.quotes[0].facts {
        if f.kind == FactKind::PackPrice {
            f.value = 2500;
        }
    }
    assert_rejected(
        "replaced price with 2500",
        p,
        &[
            (
                "facts_supported",
                Some(Side::First),
                "pack_price=60000",
                "pack_price=2500",
            ),
            ("facts_complete", Some(Side::First), "pack_price=60000", ""),
        ],
    );
}

#[test]
fn a_guess_about_a_gap_is_ignored() {
    let cases = key_cases();
    let case = &cases[1];
    let name = case["name"].as_str().unwrap();
    let request = case["request"].as_str().unwrap();
    let quotes = key_quotes(case);
    let mut proposal = worker(case, &quotes);
    proposal.quotes[1].facts.push(ProposedFact {
        kind: FactKind::Delivery,
        value: 0,
        words: "Delivery: on request".into(),
    });
    let job = QuoteJob {
        request,
        pinned: [&quotes[0].source, &quotes[1].source],
        quotes: [&quotes[0], &quotes[1]],
        today: TODAY,
    };
    let result = compare(&job, &proposal);
    assert_eq!(
        result.outcome,
        Outcome::DependsOnDelivery {
            side: Side::Second,
            break_even: Rupiah(28_000),
        },
        "{name}"
    );
    assert_eq!(result.status, VerificationStatus::Incomplete, "{name}");
    assert!(
        result.checks.iter().all(|c| c.state != CheckState::Fail),
        "{name}: {:?}",
        result.checks
    );
}

#[test]
fn a_changed_quote_needs_a_new_reading() {
    let cases = key_cases();
    let case = &cases[0];
    let request = case["request"].as_str().unwrap();
    let quotes = key_quotes(case);
    let old_b_text = std::fs::read_to_string("../../tests/fixtures/quotes/bakery-b.txt").unwrap();
    let new_b_text = old_b_text.replace("Rp78,000", "Rp70,000");
    let new_b = read_quote(new_b_text.as_bytes(), "bakery-b.txt", "2").unwrap();

    // File changed after pinning.
    let old_proposal = worker(case, &quotes);
    let changed_job = QuoteJob {
        request,
        pinned: [&quotes[0].source, &quotes[1].source],
        quotes: [&quotes[0], &new_b],
        today: TODAY,
    };
    let changed = compare(&changed_job, &old_proposal);
    assert_eq!(changed.status, VerificationStatus::Rejected, "changed file");
    assert_eq!(changed.outcome, Outcome::Unknown, "changed file");
    assert_eq!(changed.offers[0].figures, None, "changed file: first");
    assert_eq!(changed.offers[1].figures, None, "changed file: second");
    let c = changed
        .checks
        .iter()
        .find(|c| c.name == "source_unchanged" && c.side == Some(Side::Second))
        .unwrap();
    assert_eq!(c.state, CheckState::Fail, "changed file");
    assert_ne!(c.expected, c.found, "changed file");

    // File matches new pin, but proposal is for old version.
    let stale_job = QuoteJob {
        request,
        pinned: [&quotes[0].source, &new_b.source],
        quotes: [&quotes[0], &new_b],
        today: TODAY,
    };
    let stale = compare(&stale_job, &old_proposal);
    assert_eq!(stale.status, VerificationStatus::Rejected, "stale proposal");
    assert_eq!(stale.outcome, Outcome::Unknown, "stale proposal");
    assert_eq!(stale.offers[0].figures, None, "stale proposal: first");
    assert_eq!(stale.offers[1].figures, None, "stale proposal: second");
    let c = stale
        .checks
        .iter()
        .find(|c| c.name == "source_unchanged" && c.side == Some(Side::Second))
        .unwrap();
    assert_eq!(c.state, CheckState::Fail, "stale proposal");
    assert_ne!(c.expected, c.found, "stale proposal");

    // Re-pinned and re-proposed for the new version.
    let mut new_proposal = worker(case, &[quotes[0].clone(), new_b.clone()]);
    for f in &mut new_proposal.quotes[1].facts {
        if f.kind == FactKind::PackPrice {
            f.value = 70_000;
            f.words = "Price per pack: Rp70,000".into();
        }
    }
    let fresh = compare(&stale_job, &new_proposal);
    assert_eq!(
        fresh.status,
        VerificationStatus::Checked {
            purpose: QUOTES_PURPOSE.into(),
        },
        "new version"
    );
    assert_eq!(
        fresh.outcome,
        Outcome::Cheaper {
            side: Side::Second,
            saving: Rupiah(48_000),
        },
        "new version"
    );
    assert_eq!(
        fresh.offers[1].figures,
        Some(Figures {
            packs: 4,
            units: 120,
            goods: Rupiah(280_000),
            total: Some(Rupiah(292_000)),
        }),
        "new version: second figures"
    );
}

#[test]
fn every_check_shows_what_was_expected_and_found() {
    let cases = key_cases();
    let case = &cases[0];
    let name = case["name"].as_str().unwrap();
    let quotes = key_quotes(case);
    let proposal = worker(case, &quotes);
    let job = QuoteJob {
        request: case["request"].as_str().unwrap(),
        pinned: [&quotes[0].source, &quotes[1].source],
        quotes: [&quotes[0], &quotes[1]],
        today: TODAY,
    };
    let result = compare(&job, &proposal);
    assert_eq!(result, compare(&job, &proposal), "{name}: determinism");
    let first_ver = format!(
        "{}@{} {}",
        quotes[0].source.source_id, quotes[0].source.version, quotes[0].source.digest
    );
    let second_ver = format!(
        "{}@{} {}",
        quotes[1].source.source_id, quotes[1].source.version, quotes[1].source.digest
    );
    let actual: Vec<_> = result
        .checks
        .iter()
        .map(|c| {
            (
                c.name,
                c.side,
                c.state,
                c.expected.as_str(),
                c.found.as_str(),
            )
        })
        .collect();
    let expected = vec![
        (
            "source_unchanged",
            Some(Side::First),
            CheckState::Pass,
            first_ver.as_str(),
            first_ver.as_str(),
        ),
        (
            "source_unchanged",
            Some(Side::Second),
            CheckState::Pass,
            second_ver.as_str(),
            second_ver.as_str(),
        ),
        ("quantity_supported", None, CheckState::Pass, "110", "110"),
        (
            "facts_supported",
            Some(Side::First),
            CheckState::Pass,
            "3",
            "3",
        ),
        (
            "facts_supported",
            Some(Side::Second),
            CheckState::Pass,
            "3",
            "3",
        ),
        (
            "facts_complete",
            Some(Side::First),
            CheckState::Pass,
            "3",
            "3",
        ),
        (
            "facts_complete",
            Some(Side::Second),
            CheckState::Pass,
            "3",
            "3",
        ),
        (
            "whole_packs",
            Some(Side::First),
            CheckState::Pass,
            "110",
            "120",
        ),
        (
            "whole_packs",
            Some(Side::Second),
            CheckState::Pass,
            "110",
            "120",
        ),
        ("nothing_open", None, CheckState::Pass, "0", "0"),
    ];
    assert_eq!(actual, expected, "{name}");
}

#[test]
fn names_conditions_without_hiding_the_figures() {
    let fixture: Value =
        serde_json::from_str(include_str!("../../../tests/fixtures/quotes/open.json")).unwrap();
    let default_request = fixture["request"].as_str().unwrap();
    let default_first = fixture["first"].as_str().unwrap();
    let default_today = parse_day(&fixture["today"]);
    assert_eq!(default_today, TODAY);
    let cases = fixture["terms"].as_array().unwrap();
    assert_eq!(cases.len(), 19);
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let request = case["request"].as_str().unwrap_or(default_request);
        let first_text = case["first"].as_str().unwrap_or(default_first);
        let second_text = case["second"].as_str().unwrap();
        let today = case.get("today").map_or(default_today, parse_day);
        let quotes = [
            read_quote(first_text.as_bytes(), "first.txt", "1").unwrap(),
            read_quote(second_text.as_bytes(), "second.txt", "1").unwrap(),
        ];
        let proposal = auto_proposal(request, &quotes);
        let job = QuoteJob {
            request,
            pinned: [&quotes[0].source, &quotes[1].source],
            quotes: [&quotes[0], &quotes[1]],
            today,
        };
        let result = compare(&job, &proposal);
        let expected_open = case["open"].as_array().unwrap();
        assert_open(&result.open, expected_open, name);
        assert_eq!(
            result.outcome,
            parse_outcome(&case["outcome"]),
            "{name}: outcome"
        );
        let expected_status = if expected_open.is_empty() {
            VerificationStatus::Checked {
                purpose: QUOTES_PURPOSE.into(),
            }
        } else {
            VerificationStatus::Incomplete
        };
        assert_eq!(result.status, expected_status, "{name}: status");
    }
}

fn compare_texts(first: &str, second: &str) -> sandy_core::work::quotes::Comparison {
    let request = "We need at least 110 boxes.";
    let quotes = [
        read_quote(first.as_bytes(), "first.txt", "1").unwrap(),
        read_quote(second.as_bytes(), "second.txt", "1").unwrap(),
    ];
    let proposal = auto_proposal(request, &quotes);
    let job = QuoteJob {
        request,
        pinned: [&quotes[0].source, &quotes[1].source],
        quotes: [&quotes[0], &quotes[1]],
        today: TODAY,
    };
    compare(&job, &proposal)
}

#[test]
fn reads_dates_in_both_languages() {
    let first = "Packs of 24 boxes.\nRp60,000 per pack.\nDelivery Rp40,000 per order.\n";
    let base_second = "Packs of 30 boxes.\nRp78,000 per pack.\nDelivery Rp12,000 per order.\n";
    let second_wins = Outcome::Cheaper {
        side: Side::Second,
        saving: Rupiah(16_000),
    };
    for date in [
        "31 January 2027",
        "Jan 31 2027",
        "January 31, 2027",
        "31 Januari 2027",
        "31 Agu 2027",
        "1 Mei 2027",
        "2027-01-31",
        "31/01/2027",
        "31.01.2027",
        "29 February 2028",
    ] {
        let result = compare_texts(first, &format!("{base_second}Valid until {date}.\n"));
        assert!(result.open.is_empty(), "{date}: {:?}", result.open);
        assert_eq!(result.outcome, second_wins, "{date}");
        assert_eq!(
            result.status,
            VerificationStatus::Checked {
                purpose: QUOTES_PURPOSE.into(),
            },
            "{date}"
        );
    }
    for date in ["29 February 2027", "31/04/2027", "31/01/27", "31 January"] {
        let result = compare_texts(first, &format!("{base_second}Valid until {date}.\n"));
        assert_open(
            &result.open,
            &[serde_json::json!(["second", "validity_unclear", [4]])],
            date,
        );
        assert_eq!(result.outcome, second_wins, "{date}");
        assert_eq!(result.status, VerificationStatus::Incomplete, "{date}");
    }
    for date in ["23 December 2026", "23 Des 2026", "23/12/2026"] {
        let result = compare_texts(first, &format!("{base_second}Valid until {date}.\n"));
        assert_open(
            &result.open,
            &[serde_json::json!(["second", "price_expired", [4]])],
            date,
        );
        assert_eq!(result.outcome, second_wins, "{date}");
        assert_eq!(result.status, VerificationStatus::Incomplete, "{date}");
    }
}

#[test]
fn a_date_is_never_a_price() {
    let first = "Packs of 24 boxes.\nRp60,000 per pack.\nDelivery Rp40,000 per order.\n";
    let base_second = "Packs of 30 boxes.\nRp78,000 per pack.\nDelivery Rp12,000 per order.\n";
    let baseline = compare_texts(first, base_second);
    for extra in [
        "Prices valid until 30 November 2027.\n",
        "Harga per 01.02.2027\n",
    ] {
        let result = compare_texts(first, &format!("{base_second}{extra}"));
        assert_eq!(
            result.offers[1].offer.facts, baseline.offers[1].offer.facts,
            "{extra}"
        );
        assert_eq!(
            result.offers[1].figures, baseline.offers[1].figures,
            "{extra}"
        );
        assert_eq!(result.outcome, baseline.outcome, "{extra}");
        assert!(result.open.is_empty(), "{extra}: {:?}", result.open);
        assert_eq!(
            result.status,
            VerificationStatus::Checked {
                purpose: QUOTES_PURPOSE.into(),
            },
            "{extra}"
        );
    }
    let combined = compare_texts(
        first,
        "Packs of 30 boxes.\nRp78,000 per pack valid until 30 November 2026\nDelivery Rp12,000 per order.\n",
    );
    assert_eq!(combined.offers[1].offer.pack_price, Some(Rupiah(78_000)));
    assert_eq!(combined.offers[1].figures, baseline.offers[1].figures);
    assert_eq!(combined.outcome, baseline.outcome);
    assert_open(
        &combined.open,
        &[serde_json::json!(["second", "price_expired", [2]])],
        "price with expired validity",
    );
    assert_eq!(combined.status, VerificationStatus::Incomplete);
}

#[test]
fn a_known_extra_charge_blocks_the_answer() {
    let first = "Packs of 24 boxes.\nRp60,000 per pack.\nDelivery Rp40,000 per order.\n";
    let base_second = "Packs of 30 boxes.\nRp78,000 per pack.\nDelivery Rp12,000 per order.\n";
    for line in ["PPN Rp5.000\n", "Handling Rp5,000 per order.\n"] {
        let result = compare_texts(first, &format!("{base_second}{line}"));
        assert_open(
            &result.open,
            &[serde_json::json!(["second", "other_amount", [4]])],
            line,
        );
        assert_eq!(result.outcome, Outcome::Unknown, "{line}");
        assert_eq!(result.status, VerificationStatus::Incomplete, "{line}");
    }
    let vat_pct = compare_texts(first, &format!("{base_second}PPN 11%\n"));
    assert_open(
        &vat_pct.open,
        &[serde_json::json!(["second", "other_term", [4]])],
        "PPN 11%",
    );
    assert_eq!(
        vat_pct.outcome,
        Outcome::Cheaper {
            side: Side::Second,
            saving: Rupiah(16_000),
        }
    );
    assert_eq!(vat_pct.status, VerificationStatus::Incomplete);
}
