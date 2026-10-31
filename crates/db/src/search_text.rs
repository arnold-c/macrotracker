//! Search words and typo tolerance shared by the personal and catalogue
//! searches. Words are split and folded like the full-text index's
//! `unicode61 remove_diacritics 2` tokenizer. A search word that starts no
//! word exactly may still match a word it is a likely typo of.

/// Lowercase, accent-folded words of `text`.
pub(crate) fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(fold)
}

pub(crate) fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(remove_diacritic)
        .collect()
}

/// Typos allowed in a search word of this many characters: none for short
/// words, which would otherwise match almost anything.
pub(crate) fn typo_budget(length: usize) -> usize {
    match length {
        0..=4 => 0,
        5..=8 => 1,
        _ => 2,
    }
}

/// Typos needed for search word `term` to match `word`, if within its
/// budget. Words must share their first letter: first-letter typos are
/// rare, and the catalogue looks up candidate words by it.
pub(crate) fn typos(term: &[char], word: &[char]) -> Option<usize> {
    let budget = typo_budget(term.len());
    if budget == 0 || term.first() != word.first() {
        return None;
    }
    Some(prefix_typos(term, word)).filter(|&typos| typos <= budget)
}

/// Fewest single-character edits (insertion, deletion, substitution or
/// swap of neighbours) turning `term` into some prefix of `word`, so a word
/// still being typed matches too.
fn prefix_typos(term: &[char], word: &[char]) -> usize {
    // Longer prefixes would need more edits than any budget allows.
    let word = &word[..word.len().min(term.len() + 2)];
    let width = word.len() + 1;
    let mut before = vec![0; width];
    let mut previous: Vec<usize> = (0..width).collect();
    let mut current = vec![0; width];
    for i in 1..=term.len() {
        current[0] = i;
        for j in 1..width {
            let substitution = previous[j - 1] + usize::from(term[i - 1] != word[j - 1]);
            current[j] = substitution.min(previous[j] + 1).min(current[j - 1] + 1);
            if i > 1 && j > 1 && term[i - 1] == word[j - 2] && term[i - 2] == word[j - 1] {
                current[j] = current[j].min(before[j - 2] + 1);
            }
        }
        std::mem::swap(&mut before, &mut previous);
        std::mem::swap(&mut previous, &mut current);
    }
    previous.into_iter().min().unwrap_or(0)
}

/// Lowercase Latin letters whose canonical decomposition is a base letter
/// plus diacritics (Latin-1 Supplement and Latin Extended-A). Letters such
/// as "ø", "ł" and "æ" have no such decomposition and stay unchanged.
fn remove_diacritic(c: char) -> char {
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'ď' => 'd',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => 'g',
        'ĥ' => 'h',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ĵ' => 'j',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ŕ' | 'ŗ' | 'ř' => 'r',
        'ś' | 'ŝ' | 'ş' | 'š' => 's',
        'ţ' | 'ť' => 't',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ŵ' => 'w',
        'ý' | 'ÿ' | 'ŷ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typos_between(term: &str, word: &str) -> Option<usize> {
        let chars = |text: &str| text.chars().collect::<Vec<_>>();
        typos(&chars(term), &chars(word))
    }

    #[test]
    fn folds_case_and_latin_accents_into_words() {
        assert_eq!(
            words("Crème BRÛLÉE, 2% (Øl)").collect::<Vec<_>>(),
            ["creme", "brulee", "2", "øl"]
        );
    }

    #[test]
    fn allows_one_typo_from_five_letters_and_two_from_nine() {
        for (term, word, expected) in [
            ("chiken", "chicken", Some(1)),
            ("chikcen", "chicken", Some(1)),
            ("chickn", "chicken", Some(1)),
            ("chockn", "chicken", None),
            ("bannana", "banana", Some(1)),
            ("yoguhrt", "yoghurt", Some(1)),
            ("brocoli", "broccoli", Some(1)),
            ("brocolli", "broccoli", None),
            ("chiken", "chickpeas", None),
            ("spagheti", "spaghetti", Some(1)),
            ("mozarela", "mozzarella", None),
            ("mozarella", "mozzarella", Some(1)),
            ("mozarelal", "mozzarella", Some(2)),
            ("chkn", "chicken", None),
            ("egs", "eggs", None),
            ("hicken", "chicken", None),
            ("chicken", "chicken", Some(0)),
        ] {
            assert_eq!(typos_between(term, word), expected, "{term} → {word}");
        }
    }
}
