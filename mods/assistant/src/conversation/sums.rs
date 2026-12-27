use crate::collect::voice::phrases;

const AS_SAID: [(&str, &str); 17] = [
    ("×", " times "),
    ("*", " times "),
    ("+", " plus "),
    ("÷", " over "),
    ("/", " over "),
    (" - ", " minus "),
    (" − ", " minus "),
    ("%", " percent "),
    ("^", " power "),
    ("multiplied by", "times"),
    ("divided by", "over"),
    ("take away", "minus"),
    ("to the power of", "power"),
    ("per cent", "percent"),
    ("squared", "power 2"),
    ("cubed", "power 3"),
    ("square root of", "root"),
];
const BEFORE: [&str; 20] = [
    "what",
    "whats",
    "is",
    "how",
    "much",
    "many",
    "calculate",
    "compute",
    "work",
    "out",
    "tell",
    "me",
    "can",
    "could",
    "you",
    "please",
    "the",
    "sum",
    "does",
    "do",
];
const AFTER: [&str; 6] = ["equal", "equals", "make", "makes", "please", "is"];

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Number(f64),
    Sign(char),
}

fn parts(words: &[&str]) -> Option<Vec<Part>> {
    let mut parts = Vec::new();
    let mut root = false;
    for word in words {
        let share = match *word {
            "half" => Some(0.5),
            "quarter" => Some(0.25),
            "third" => Some(1. / 3.),
            _ => None,
        };
        if let Some(number) = share.or_else(|| word.parse::<f64>().ok()) {
            let number = if root { number.sqrt() } else { number };
            root = false;
            match parts.last_mut() {
                Some(Part::Number(before)) if *before % 100. == 0. && *before > number => {
                    *before += number;
                }
                Some(Part::Number(_)) => return None,
                _ => parts.push(Part::Number(number)),
            }
            continue;
        }
        let larger = match *word {
            "percent" => 0.01,
            "hundred" => 100.,
            "thousand" => 1e3,
            "million" => 1e6,
            "billion" => 1e9,
            _ => {
                match *word {
                    "plus" => parts.push(Part::Sign('+')),
                    "minus" => parts.push(Part::Sign('-')),
                    "times" | "x" | "of" => parts.push(Part::Sign('*')),
                    "over" => parts.push(Part::Sign('/')),
                    "power" => parts.push(Part::Sign('^')),
                    "root" => root = true,
                    "a" | "and" => {}
                    _ => return None,
                }
                continue;
            }
        };
        let Some(Part::Number(number)) = parts.last_mut() else {
            return None;
        };
        *number *= larger;
    }
    (!root).then_some(parts)
}

fn joined(parts: &[Part], signs: &[&[char]]) -> Option<f64> {
    let Some((first, tighter)) = signs.split_first() else {
        return match parts {
            [Part::Number(number)] => Some(*number),
            [Part::Sign('-'), Part::Number(number)] => Some(-number),
            _ => None,
        };
    };
    let at = parts
        .iter()
        .enumerate()
        .skip(1)
        .rev()
        .find_map(|(at, part)| match part {
            Part::Sign(sign) if first.contains(sign) => Some((at, *sign)),
            _ => None,
        });
    let Some((at, sign)) = at else {
        return joined(parts, tighter);
    };
    let (one, other) = (
        joined(&parts[..at], signs)?,
        joined(&parts[at + 1..], tighter)?,
    );
    Some(match sign {
        '+' => one + other,
        '-' => one - other,
        '*' => one * other,
        '/' => one / other,
        _ => one.powf(other),
    })
}

fn written(number: f64) -> String {
    let short = format!("{number:.4}");
    short.trim_end_matches('0').trim_end_matches('.').to_owned()
}

pub fn worked_out(said: &str) -> Option<String> {
    let mut plain = String::new();
    let letters = said.to_lowercase().chars().collect::<Vec<_>>();
    for (at, letter) in letters.iter().enumerate() {
        let is_digit = |at: usize| letters.get(at).is_some_and(char::is_ascii_digit);
        if *letter != ',' || !(at > 0 && is_digit(at - 1) && is_digit(at + 1)) {
            plain.push(*letter);
        }
    }
    for (words, sign) in AS_SAID {
        plain = plain.replace(words, sign);
    }
    let heard = phrases::words(&plain);
    let heard = heard
        .iter()
        .map(|word| word.said.as_str())
        .collect::<Vec<_>>();
    let from = heard
        .iter()
        .take_while(|word| BEFORE.contains(word))
        .count();
    let after = heard[from..].iter().rev();
    let to = heard.len() - after.take_while(|word| AFTER.contains(word)).count();
    let parts = parts(&heard[from..to])?;
    let is_sum = parts.len() > 2 || heard.contains(&"root") && parts.len() == 1;
    let sum = is_sum
        .then(|| joined(&parts, &[&['+', '-'], &['*', '/'], &['^']]))
        .flatten()?;
    Some(if sum.is_finite() {
        format!("That is {}", written(sum))
    } else {
        "That has no answer".to_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sum_is_worked_out_and_not_guessed() {
        for (said, sum) in [
            ("What's seventeen times twenty three?", "391"),
            ("what is 15% of 240", "36"),
            ("fifteen percent of two hundred and forty", "36"),
            ("2 + 3 × 4", "14"),
            ("ten minus four minus three", "3"),
            ("100 divided by 8", "12.5"),
            ("what is 1,250 plus 3.5", "1253.5"),
            ("half of ninety", "45"),
            ("what is a quarter of 60", "15"),
            ("five squared", "25"),
            ("what's the square root of 144", "12"),
            ("two thousand times three", "6000"),
            ("how much is 10 over 3 please", "3.3333"),
        ] {
            assert_eq!(
                worked_out(said).as_deref(),
                Some(format!("That is {sum}").as_str()),
                "{said}"
            );
        }
        assert_eq!(
            worked_out("8 divided by 0").as_deref(),
            Some("That has no answer")
        );
    }

    #[test]
    fn what_is_no_sum_is_left_alone() {
        for said in [
            "volume to 30",
            "what is 5",
            "how many ounces in a cup",
            "set a timer for 10 minutes",
            "what is love",
            "times are hard",
            "how much is 5 pounds in euros",
            "",
        ] {
            assert_eq!(worked_out(said), None, "{said}");
        }
    }
}
