const KEYWORDS: [&str; 12] = [
    "code",
    "otp",
    "pin",
    "verification",
    "verify",
    "password",
    "codigo",
    "código",
    "codice",
    "kod",
    "رمز",
    "كود",
];
const STEMS: [&str; 2] = ["κωδικ", "επαληθευσ"];
const OTHER_CODES: [&str; 12] = [
    "zip", "postal", "post", "area", "country", "promo", "coupon", "voucher", "discount",
    "tracking", "error", "dial",
];
const OTHER_NUMBERS: [&str; 12] = [
    "ending",
    "ends",
    "ref",
    "reference",
    "order",
    "invoice",
    "id",
    "no",
    "tel",
    "phone",
    "call",
    "τηλ",
];
const MONEY: [&str; 9] = [
    "eur", "usd", "gbp", "chf", "inr", "rs", "euro", "euros", "ευρω",
];
const MONTHS: [&str; 24] = [
    "jan",
    "january",
    "feb",
    "february",
    "mar",
    "march",
    "apr",
    "april",
    "may",
    "jun",
    "june",
    "jul",
    "july",
    "aug",
    "august",
    "sep",
    "september",
    "oct",
    "october",
    "nov",
    "november",
    "dec",
    "december",
    "sept",
];
const GAP: usize = 30;

fn fold(letter: char) -> char {
    match letter.to_lowercase().next().unwrap_or(letter) {
        'ά' => 'α',
        'έ' => 'ε',
        'ή' => 'η',
        'ί' | 'ϊ' | 'ΐ' => 'ι',
        'ό' => 'ο',
        'ύ' | 'ϋ' | 'ΰ' => 'υ',
        'ώ' => 'ω',
        'ς' => 'σ',
        lower => lower,
    }
}

fn words(text: &[char]) -> Vec<(usize, usize, String)> {
    let mut found = Vec::new();
    let mut start = None;
    for at in 0..=text.len() {
        if text.get(at).is_some_and(|letter| letter.is_alphabetic()) {
            start.get_or_insert(at);
        } else if let Some(from) = start.take() {
            found.push((from, at, text[from..at].iter().collect()));
        }
    }
    found
}

fn keywords(words: &[(usize, usize, String)]) -> Vec<(usize, usize)> {
    words
        .iter()
        .enumerate()
        .filter(|(at, (_, _, word))| {
            let plain = word.strip_suffix('s').unwrap_or(word);
            let before = at.checked_sub(1).map(|at| words[at].2.as_str());
            let after = words.get(at + 1).map(|next| next.2.as_str());
            (KEYWORDS.contains(&plain) || STEMS.iter().any(|stem| word.starts_with(stem)))
                && !before.is_some_and(|before| OTHER_CODES.contains(&before))
                && after != Some("postal")
        })
        .map(|(_, (from, to, _))| (*from, *to))
        .collect()
}

fn run(text: &[char], from: usize) -> usize {
    text[from..]
        .iter()
        .take_while(|letter| letter.is_ascii_digit())
        .count()
}

fn labelled_otherwise(text: &[char], start: usize) -> bool {
    let mut at = start;
    while at > 0 && matches!(text[at - 1], ' ' | '.' | ':' | ',') {
        at -= 1;
    }
    if at == 0 {
        return false;
    }
    let previous = text[at - 1];
    if "€$£¥₹©".contains(previous) {
        return true;
    }
    if previous.is_ascii_digit() && start - at == 1 {
        return true;
    }
    let mut known = words(&text[..at]);
    let Some((_, end, mut word)) = known.pop() else {
        return false;
    };
    if end != at {
        let day = text[end..at]
            .iter()
            .filter(|letter| letter.is_ascii_digit())
            .count();
        return (1..=2).contains(&day) && MONTHS.contains(&word.as_str());
    }
    if matches!(word.as_str(), "in" | "with") {
        word = known.pop().map(|(_, _, word)| word).unwrap_or_default();
    }
    OTHER_NUMBERS.contains(&word.as_str())
        || MONEY.contains(&word.as_str())
        || MONTHS.contains(&word.as_str())
}

fn goes_on(text: &[char], end: usize) -> bool {
    let next = text.get(end).copied();
    if next.is_some_and(|letter| letter.is_alphanumeric() || letter == '…') {
        return true;
    }
    if next.is_some_and(|letter| " -./,:".contains(letter))
        && text.get(end + 1).is_some_and(char::is_ascii_digit)
    {
        return true;
    }
    let after = text[end..]
        .iter()
        .skip_while(|letter| **letter == ' ')
        .take(5)
        .collect::<String>();
    after.starts_with(['€', '$', '£'])
        || MONEY.iter().any(|money| {
            words(&after.chars().collect::<Vec<_>>())
                .first()
                .is_some_and(|word| word.0 == 0 && word.2 == *money)
        })
}

fn candidates(text: &[char]) -> Vec<(usize, usize, String)> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let first = run(text, at);
        if first == 0 {
            at += 1;
            continue;
        }
        let mut end = at + first;
        let second = if text
            .get(end)
            .is_some_and(|letter| matches!(letter, ' ' | '-'))
        {
            run(text, end + 1)
        } else {
            0
        };
        let grouped = (2..=4).contains(&first) && (2..=4).contains(&second);
        if grouped {
            end += 1 + second;
        }
        let joined = at
            .checked_sub(1)
            .is_some_and(|before| text[before].is_alphanumeric() || "*#-/".contains(text[before]));
        if (grouped || (4..=8).contains(&first))
            && !joined
            && !labelled_otherwise(text, at)
            && !goes_on(text, end)
        {
            found.push((
                at,
                end,
                text[at..end]
                    .iter()
                    .filter(|letter| letter.is_ascii_digit())
                    .collect(),
            ));
        }
        at = end;
    }
    found
}

fn search(text: &str) -> Vec<String> {
    let folded = text.chars().map(fold).collect::<Vec<_>>();
    let keys = keywords(&words(&folded));
    let near = |start: usize, end: usize| {
        keys.iter().any(|&(from, to)| {
            let between = if to <= start {
                to..start
            } else {
                end..from.max(end)
            };
            between.len() <= GAP && !folded[between].contains(&'\n')
        })
    };
    let mut codes = candidates(&folded)
        .into_iter()
        .filter(|(start, end, _)| near(*start, *end))
        .map(|(_, _, digits)| digits)
        .collect::<Vec<_>>();
    codes.sort();
    codes.dedup();
    codes
}

pub fn find(title: &str, text: &str) -> Option<String> {
    let mut found = search(text);
    if found.is_empty() {
        found = search(title);
    }
    (found.len() == 1).then(|| found.remove(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_code_beside_its_word_is_found() {
        for (text, code) in [
            ("Your verification code is 482913", "482913"),
            ("482913 is your OTP.", "482913"),
            ("G-code: 123 456", "123456"),
            ("Ο κωδικός σας είναι 7788", "7788"),
            ("Use PIN 0042 to sign in. Do not share it.", "0042"),
        ] {
            assert_eq!(find("", text).as_deref(), Some(code), "{text}");
        }
        assert_eq!(
            find("Code 5521", "Sign in request").as_deref(),
            Some("5521")
        );
    }

    #[test]
    fn doubt_copies_nothing() {
        for text in [
            "Your code is 1234 or 5678",
            "Call 210-555-1234 about your code",
            "Code: your card ending in 4321",
            "Password changed on 23/11/2026",
            "Password changed on 24 November 2026",
            "Verify the payment of EUR 1500",
            "Verify the payment of 1500 EUR",
            "Your zip code 90210",
            "Promo code 2026 inside",
            "Order 123456 has shipped",
            "Meet at 1800",
            "The code is on the next line\n\n123456",
            "code 1234…",
        ] {
            assert_eq!(find("", text), None, "{text}");
        }
    }
}
