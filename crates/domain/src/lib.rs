//! Immutable puzzle format, validation and answer matching shared by import and play.
use std::collections::HashSet;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

pub const ROUND_COUNT: usize = 7;
pub const ROUND_MS: i64 = 25_000;
pub const MAX_ANSWER_CHARS: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedScore {
    pub puzzle_number: u32,
    pub score: u16,
    pub tiers: Vec<Option<Tier>>,
    pub symbols: Vec<String>,
}

/// Parse the plain-text Krillion share format and reject totals inconsistent
/// with its seven rarity symbols. This validates format only, not authenticity.
pub fn parse_shared_score(input: &str) -> Result<SharedScore, String> {
    let lines: Vec<_> = input
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if lines.len() < 3 {
        return Err("Paste the complete three-line Krillion result.".into());
    }
    let header = lines[0]
        .strip_prefix("Krillion #")
        .ok_or("Result must start with `Krillion #number`.")?;
    let number_text = &header[..header.bytes().take_while(u8::is_ascii_digit).count()];
    if number_text.is_empty() {
        return Err("Missing dive number.".into());
    }
    let puzzle_number: u32 = number_text.parse().map_err(|_| "Invalid dive number.")?;
    if puzzle_number == 0 {
        return Err("Invalid dive number.".into());
    }
    let marker = header[number_text.len()..].trim();
    if !marker.is_empty() && marker != ":shrimp:" && marker != "🦐" {
        return Err("Krillion result header is missing its shrimp marker.".into());
    }
    let score_text = lines[1];
    if !score_text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("Invalid score line.".into());
    }
    let score: u16 = score_text.parse().map_err(|_| "Invalid score line.")?;
    if score > 700 {
        return Err("Krillion scores must be between 0 and 700.".into());
    }
    let row = lines[2];
    let symbols = [
        (":izakaya_lantern:", Some(Tier::Deep)),
        (":black_medium_square:", None),
        (":black_large_square:", None),
        (":bubbles:", Some(Tier::Plankton)),
        (":clown:", Some(Tier::Clever)),
        (":hook:", Some(Tier::Clever)),
        (":fish:", Some(Tier::Schooler)),
        (":squid:", Some(Tier::Rare)),
        (":star2:", Some(Tier::Krillion)),
        ("⬛️", None),
        ("⬛", None),
        ("🫧", Some(Tier::Plankton)),
        ("🤡", Some(Tier::Clever)),
        ("🪝", Some(Tier::Clever)),
        ("🐟", Some(Tier::Schooler)),
        ("🦑", Some(Tier::Rare)),
        ("🏮", Some(Tier::Deep)),
        ("🌟", Some(Tier::Krillion)),
    ];
    let mut parsed = Vec::new();
    let mut parsed_symbols = Vec::new();
    let mut remaining = row;
    while !remaining.trim_start().is_empty() {
        remaining = remaining.trim_start();
        if let Some((name, tier)) = symbols
            .iter()
            .find(|(name, _)| remaining.starts_with(*name))
        {
            parsed.push(*tier);
            let glyph = match *name {
                ":black_medium_square:" | ":black_large_square:" => "⬛",
                ":bubbles:" => "🫧",
                ":clown:" => "🤡",
                ":hook:" => "🪝",
                ":fish:" => "🐟",
                ":squid:" => "🦑",
                ":izakaya_lantern:" => "🏮",
                ":star2:" => "🌟",
                other => other,
            };
            parsed_symbols.push(glyph.to_owned());
            remaining = &remaining[name.len()..];
        } else if remaining.starts_with(':') {
            let Some(end) = remaining[1..].find(':') else {
                return Err("Unrecognized rarity emoji in result row.".into());
            };
            remaining = &remaining[end + 2..];
        } else {
            // Other reactions and commentary are not Krillion result symbols.
            remaining = &remaining[remaining.chars().next().unwrap().len_utf8()..];
        }
    }
    if parsed.len() != 7 {
        return Err("The result must contain exactly seven rarity emojis.".into());
    }
    let expected: u32 = parsed.iter().flatten().map(Tier::points).sum();
    if expected != u32::from(score) {
        return Err(format!(
            "Emoji row adds up to {expected}, but the score says {score}."
        ));
    }
    Ok(SharedScore {
        puzzle_number,
        score,
        tiers: parsed,
        symbols: parsed_symbols,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Puzzle {
    pub schema_version: u32,
    pub id: String,
    pub date: String,
    pub prompts: Vec<Prompt>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Prompt {
    pub id: String,
    pub text: String,
    pub answers: Vec<Answer>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answer {
    pub canonical: String,
    pub aliases: Vec<String>,
    pub tier: Tier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    Plankton,
    Clever,
    Schooler,
    Rare,
    Deep,
    Krillion,
}

impl Tier {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Plankton => "plankton",
            Self::Clever => "clever",
            Self::Schooler => "schooler",
            Self::Rare => "rare",
            Self::Deep => "deep",
            Self::Krillion => "krillion",
        }
    }

    pub fn points(&self) -> u32 {
        match self {
            Self::Plankton => 10,
            Self::Clever => 15,
            Self::Schooler => 30,
            Self::Rare => 60,
            Self::Deep => 85,
            Self::Krillion => 100,
        }
    }
}

pub fn normalize(value: &str) -> String {
    value
        .nfkc()
        .collect::<String>()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl Answer {
    fn labels(&self) -> impl Iterator<Item = &String> {
        std::iter::once(&self.canonical).chain(&self.aliases)
    }
}

impl Prompt {
    pub fn match_answer(&self, input: &str) -> Option<Tier> {
        self.lookup(input).map(|answer| answer.tier)
    }

    pub fn lookup(&self, input: &str) -> Option<&Answer> {
        let key = normalize(input);
        self.answers
            .iter()
            .find(|answer| answer.labels().any(|label| normalize(label) == key))
    }
}

impl Puzzle {
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("expected schemaVersion 1".into());
        }
        if self.id.trim().is_empty() {
            return Err("missing puzzle ID".into());
        }
        let date = NaiveDate::parse_from_str(&self.date, "%Y-%m-%d");
        if self.date.len() != 10 || !date.is_ok_and(|d| d.to_string() == self.date) {
            return Err("date must be a valid YYYY-MM-DD".into());
        }
        if self.prompts.len() != ROUND_COUNT {
            return Err(format!("expected {ROUND_COUNT} prompts"));
        }
        let mut ids = HashSet::new();
        for prompt in &self.prompts {
            let id = prompt.id.trim();
            if id.is_empty() || !ids.insert(id) {
                return Err(format!("missing or duplicate prompt ID '{id}'"));
            }
            if prompt.text.trim().is_empty() || prompt.answers.is_empty() {
                return Err(format!("prompt '{id}' needs text and answers"));
            }
            let mut labels = HashSet::new();
            for label in prompt.answers.iter().flat_map(Answer::labels) {
                let key = normalize(label);
                if key.is_empty() || label.chars().count() > MAX_ANSWER_CHARS {
                    return Err(format!(
                        "prompt '{id}' has a blank or overlong answer or alias"
                    ));
                }
                if !labels.insert(key) {
                    return Err(format!(
                        "prompt '{id}' repeats normalized answer or alias '{label}'"
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn puzzle() -> Puzzle {
        Puzzle {
            schema_version: 1,
            id: "test".into(),
            date: "2028-02-29".into(),
            prompts: (0..ROUND_COUNT)
                .map(|n| Prompt {
                    id: n.to_string(),
                    text: format!("Prompt {n}"),
                    answers: vec![Answer {
                        canonical: "Black-and-white".into(),
                        aliases: vec!["Black and white".into()],
                        tier: Tier::Rare,
                    }],
                })
                .collect(),
        }
    }

    #[test]
    fn parses_shared_result_and_checks_seven_tier_total() {
        let parsed = parse_shared_score("Krillion #155 :shrimp:\n415\n:squid::squid::izakaya_lantern::squid::fish::squid::squid:").unwrap();
        assert_eq!(parsed.puzzle_number, 155);
        assert_eq!(parsed.score, 415);
        assert_eq!(parsed.tiers.len(), 7);
        assert!(parse_shared_score("Krillion #155 :shrimp:\n400\n:squid::squid::izakaya_lantern::squid::fish::squid::squid:").is_err());
        assert!(parse_shared_score("Krillion #155 :shrimp:\n415\n:squid::squid:").is_err());
    }

    #[test]
    fn parses_rendered_emoji_and_zero_point_square() {
        let parsed = parse_shared_score("Krillion #158 🦐\n195\n🫧🐟🐟⬛🫧🏮🐟").unwrap();
        assert_eq!(parsed.puzzle_number, 158);
        assert_eq!(parsed.score, 195);
        assert_eq!(parsed.tiers.len(), 7);
        assert_eq!(parsed.tiers[3], None);
        assert!(parse_shared_score("Krillion #158 🦐\n196\n🫧🐟🐟⬛🫧🏮🐟").is_err());
        assert!(parse_shared_score("Krillion #158 🦐\r\n195\r\n🫧 🐟 🐟 ⬛ 🫧 🏮 🐟").is_ok());
        assert!(parse_shared_score("Krillion #158 missing 🦐\n195\n🫧🐟🐟⬛🫧🏮🐟").is_err());
        assert!(parse_shared_score("Krillion #158 🦐\n+195\n🫧🐟🐟⬛🫧🏮🐟").is_err());
    }

    #[test]
    fn parses_historical_discord_share_variants() {
        assert!(
            parse_shared_score(
                "Krillion #154 :shrimp:\n260\n:squid::bubbles::squid::fish::bubbles::fish::squid:"
            )
            .is_ok()
        );
        assert!(parse_shared_score("Krillion #154 :shrimp:\n425\n:squid::star2::squid::fish::izakaya_lantern::fish::squid:").is_ok());
        assert!(
            parse_shared_score(
                "Krillion #155\n330\n:fish::squid::squid::fish::squid::squid::fish:"
            )
            .is_ok()
        );
        assert!(parse_shared_score("Krillion #158:shrimp:\n450\n:fish: :squid::fish::izakaya_lantern: :star2::izakaya_lantern: :squid:").is_ok());
        assert!(parse_shared_score("Krillion #158 :shrimp:\n455\n:izakaya_lantern::izakaya_lantern::fish::izakaya_lantern::black_medium_square::izakaya_lantern::izakaya_lantern:").is_ok());
        assert!(parse_shared_score("Krillion #158 :shrimp:\n465\n:izakaya_lantern::izakaya_lantern::fish::izakaya_lantern::black_medium_square::izakaya_lantern::izakaya_lantern:").is_err());
        assert!(parse_shared_score("Krillion #155 :shrimp:\n305\n:fish::fish::squid::verma: :fish::izakaya_lantern::squid::bubbles:").is_ok());
        assert!(parse_shared_score("Krillion #154 :shrimp:\n260\n:squid::bubbles::squid::fish::bubbles::fish::squid: fawk fawk fawk").is_ok());
        assert!(parse_shared_score("Krillion #154 :shrimp:\n15\n🪝⬛⬛⬛⬛⬛⬛").is_ok());
        assert!(parse_shared_score("Krillion #154 :shrimp:\n100\n🌟⬛⬛⬛⬛⬛⬛").is_ok());
    }

    #[test]
    fn preserves_mapped_emoji_variants_and_ignores_unmapped_symbols() {
        let parsed = parse_shared_score(
            "Krillion #158 :shrimp:\n25\n:hook::bubbles::black_medium_square::black_large_square:⬛⬛⬛ :verma:",
        )
        .unwrap();
        assert_eq!(parsed.symbols, ["🪝", "🫧", "⬛", "⬛", "⬛", "⬛", "⬛"]);
        assert_eq!(parsed.score, 25);
    }

    #[test]
    fn tiers_have_stable_names_and_values() {
        use Tier::*;
        let tiers = [Plankton, Clever, Schooler, Rare, Deep, Krillion];
        assert_eq!(tiers.map(|t| t.points()), [10, 15, 30, 60, 85, 100]);
        for tier in tiers {
            assert_eq!(serde_json::to_value(tier).unwrap(), tier.as_str());
        }
    }

    #[test]
    fn matches_normalized_alias_without_guessing_punctuation() {
        let p = puzzle();
        let prompt = &p.prompts[0];
        assert_eq!(
            prompt.match_answer(" ＢLaCK\t and\u{a0}  WHITE "),
            Some(Tier::Rare)
        );
        assert_eq!(prompt.match_answer("black-and-white"), Some(Tier::Rare));
        assert_eq!(prompt.match_answer("black & white"), None);
    }

    #[test]
    fn validation_rejects_ambiguous_or_incomplete_puzzles() {
        let mut p = puzzle();
        assert!(p.validate().is_ok());
        p.prompts[0].answers.push(Answer {
            canonical: " BLACK and  white ".into(),
            aliases: vec![],
            tier: Tier::Clever,
        });
        assert!(p.validate().is_err());
        p.prompts[0].answers.pop();
        p.date = "2027-02-29".into();
        assert!(p.validate().is_err());
        p.date = "2027-02-28".into();
        p.prompts[0].id = p.prompts[1].id.clone();
        assert!(p.validate().is_err());
        p.prompts.remove(0);
        assert!(p.validate().is_err());
    }
}
