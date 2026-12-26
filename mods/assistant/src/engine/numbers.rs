const ONES: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
const SHARES: [(&str, f64); 7] = [
    ("half", 50.),
    ("quarter", 25.),
    ("third", 33.),
    ("quarters", 75.),
    ("maximum", 100.),
    ("max", 100.),
    ("full", 100.),
];

fn pieces(text: &str) -> Vec<String> {
    let letters = text.to_lowercase().chars().collect::<Vec<_>>();
    let mut found = Vec::new();
    let mut at = 0;
    while at < letters.len() {
        let from = at;
        if letters[at].is_ascii_digit() {
            while letters.get(at).is_some_and(char::is_ascii_digit) {
                at += 1;
            }
            if matches!(letters.get(at), Some('.' | ','))
                && letters.get(at + 1).is_some_and(char::is_ascii_digit)
            {
                at += 1;
                while letters.get(at).is_some_and(char::is_ascii_digit) {
                    at += 1;
                }
            }
        } else if letters[at].is_ascii_lowercase() {
            while letters.get(at).is_some_and(char::is_ascii_lowercase) {
                at += 1;
            }
        } else {
            at += 1;
            continue;
        }
        found.push(letters[from..at].iter().collect());
    }
    found
}

#[derive(Default)]
struct Sum {
    found: Vec<f64>,
    sum: u64,
    open: bool,
}

impl Sum {
    fn end(&mut self) {
        if self.open {
            self.found.push(self.sum as f64);
        }
        (self.sum, self.open) = (0, false);
    }

    fn add(&mut self, more: u64) {
        self.sum += more;
        self.open = true;
    }

    fn times(&mut self, by: u64) {
        self.sum = self.sum.max(1) * by;
        self.open = true;
    }
}

pub fn numbers_in(text: &str) -> Vec<f64> {
    let mut all = Sum::default();
    for piece in pieces(text) {
        let one = ONES.iter().position(|word| *word == piece);
        let ten = TENS.iter().position(|word| *word == piece);
        if piece.starts_with(|letter: char| letter.is_ascii_digit()) {
            all.end();
            all.found.extend(piece.replace(',', ".").parse::<f64>());
        } else if let Some(one) = one {
            if all.open
                && (!all.sum.is_multiple_of(10)
                    || one > 9 && !all.sum.is_multiple_of(100)
                    || all.sum == 0)
            {
                all.end();
            }
            all.add(one as u64);
        } else if let Some(ten) = ten {
            if all.open && !all.sum.is_multiple_of(100) {
                all.end();
            }
            all.add((ten as u64 + 2) * 10);
        } else if piece == "hundred" {
            all.times(100);
        } else if piece == "thousand" {
            all.times(1_000);
        } else if piece != "and" || !all.open {
            all.end();
        }
        all.found.extend(
            SHARES
                .iter()
                .filter(|(word, _)| *word == piece)
                .map(|(_, share)| share),
        );
    }
    all.end();
    all.found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_found_however_they_are_said() {
        for (said, numbers) in [
            ("volume thirty five", vec![35.]),
            ("a hundred and twenty minutes", vec![120.]),
            ("two thousand", vec![2_000.]),
            ("from 7 to eight", vec![7., 8.]),
            ("21.5 degrees or 21,5", vec![21.5, 21.5]),
            ("half past ten", vec![50., 10.]),
            ("twenty twenty", vec![20., 20.]),
            ("nothing here", vec![]),
        ] {
            assert_eq!(numbers_in(said), numbers, "{said}");
        }
    }
}
