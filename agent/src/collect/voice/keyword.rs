use super::change;
use super::phrases::skipped;
use crate::config::Config;

const SHORTEST: usize = 4;
const MOST_WORDS: usize = 3;

fn proper(typed: &str) -> Result<String, String> {
    if typed.contains(['{', '}']) {
        return Err("A keyword is plain words, without braces".to_owned());
    }
    let words = typed
        .split(|letter: char| !letter.is_alphanumeric() && letter != '\'')
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>();
    if words.len() > MOST_WORDS {
        return Err("Use at most three words".to_owned());
    }
    let letters = words
        .iter()
        .filter(|word| !skipped(word))
        .map(|word| word.chars().count())
        .sum::<usize>();
    if !words.is_empty() && letters < SHORTEST {
        return Err(
            "Choose a longer word. Short ones are heard by mistake in ordinary talk".to_owned(),
        );
    }
    Ok(words.join(" "))
}

pub fn choose(config: &Config, typed: &str) -> Result<(), String> {
    let keyword = proper(typed)?;
    change(config, |kept| kept.keyword = keyword)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keyword_is_a_few_plain_words_and_not_too_short() {
        assert_eq!(proper(" Slate! "), Ok("slate".to_owned()));
        assert_eq!(proper("Hey Slate"), Ok("hey slate".to_owned()));
        assert_eq!(proper(""), Ok(String::new()));
        assert!(proper("pc").is_err());
        assert!(proper("my pc").is_err());
        assert!(proper("{app}").is_err());
        assert!(proper("one two three four").is_err());
    }
}
