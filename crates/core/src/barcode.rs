//! Barcode (GTIN) normalisation.
//!
//! Every barcode is stored as a 14-digit GTIN, so a UPC-A scanned as
//! 12 digits matches the same product stored by USDA as 14 digits or by
//! Open Food Facts as 13.

/// Normalises an EAN-8, UPC-A, EAN-13 or GTIN-14 to 14 digits.
/// Returns `None` for anything else or a wrong check digit.
pub fn normalize(code: &str) -> Option<String> {
    let code = code.trim();
    let valid = matches!(code.len(), 8 | 12 | 13 | 14)
        && code.bytes().all(|b| b.is_ascii_digit())
        && has_valid_check_digit(code);
    valid.then(|| format!("{code:0>14}"))
}

/// Expands an 8-digit UPC-E (as reported by a scanner) to UPC-A, then
/// normalises it.
pub fn normalize_upc_e(code: &str) -> Option<String> {
    let digits: Vec<char> = code.trim().chars().collect();
    if digits.len() != 8 || !digits.iter().all(char::is_ascii_digit) || !matches!(digits[0], '0' | '1') {
        return None;
    }
    let (system, d, check) = (digits[0], &digits[1..7], digits[7]);
    let body: String = match d[5] {
        '0' | '1' | '2' => format!("{}{}{}0000{}{}{}", d[0], d[1], d[5], d[2], d[3], d[4]),
        '3' => format!("{}{}{}00000{}{}", d[0], d[1], d[2], d[3], d[4]),
        '4' => format!("{}{}{}{}00000{}", d[0], d[1], d[2], d[3], d[4]),
        _ => format!("{}{}{}{}{}0000{}", d[0], d[1], d[2], d[3], d[4], d[5]),
    };
    normalize(&format!("{system}{body}{check}"))
}

/// GS1 mod-10: weights 3,1,3,… from the digit left of the check digit.
fn has_valid_check_digit(code: &str) -> bool {
    let digits: Vec<u32> = code.chars().filter_map(|c| c.to_digit(10)).collect();
    let (check, body) = digits.split_last().expect("non-empty");
    let sum: u32 = body
        .iter()
        .rev()
        .enumerate()
        .map(|(i, d)| if i % 2 == 0 { d * 3 } else { *d })
        .sum();
    (10 - sum % 10) % 10 == *check
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_upc_a_and_ean_13_to_14_digits() {
        assert_eq!(normalize("027000612323").as_deref(), Some("00027000612323"));
        assert_eq!(normalize("0027000612323").as_deref(), Some("00027000612323"));
        assert_eq!(normalize("00027000612323").as_deref(), Some("00027000612323"));
    }

    #[test]
    fn accepts_ean_8() {
        assert_eq!(normalize("96385074").as_deref(), Some("00000096385074"));
    }

    #[test]
    fn rejects_bad_check_digits_lengths_and_characters() {
        assert_eq!(normalize("027000612324"), None);
        assert_eq!(normalize("12345"), None);
        assert_eq!(normalize("02700061232x"), None);
    }

    #[test]
    fn expands_upc_e() {
        // UPC-E 04252614 = UPC-A 042100005264.
        assert_eq!(normalize_upc_e("04252614").as_deref(), Some("00042100005264"));
        assert_eq!(normalize_upc_e("24252614"), None, "number system must be 0 or 1");
    }
}
