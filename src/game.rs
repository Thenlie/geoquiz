//! Quiz state: answer matching, score and timer.

use crate::data::Country;
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TimerMode {
    /// No limit; reports how long the game took.
    CountUp,
    /// Game ends when this much time has passed.
    Countdown(Duration),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Won,
    GaveUp,
    TimeUp,
}

/// Lowercase, strip diacritics, and drop everything that is not a letter, so
/// "South Korea", "southkorea" and "Côte d'Ivoire" / "cotedivoire" compare equal.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars().flat_map(char::to_lowercase) {
        let folded = match ch {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            other => other,
        };
        if folded.is_ascii_lowercase() {
            out.push(folded);
        }
    }
    out
}

pub struct Game {
    /// Countries that are part of this quiz (false = drawn but not asked).
    pub active: Vec<bool>,
    pub found: Vec<bool>,
    pub last_found: Option<usize>,
    pub found_count: usize,
    pub total: usize,
    pub input: String,
    /// One-line feedback shown next to the input.
    pub message: String,
    pub mode: TimerMode,
    /// Normalized answer -> country index.
    answers: HashMap<String, usize>,
    started: Instant,
    ended: Option<(Outcome, Duration)>,
}

impl Game {
    pub fn new(countries: &[Country], active: Vec<bool>, mode: TimerMode) -> Self {
        let mut answers = HashMap::new();
        for (index, country) in countries.iter().enumerate() {
            if !active[index] {
                continue;
            }
            for name in std::iter::once(&country.name).chain(&country.aliases) {
                answers.insert(normalize(name), index);
                // "Antigua & Barbuda" / "Antigua Barbuda" for "Antigua and Barbuda".
                if name.contains(" and ") {
                    answers.insert(normalize(&name.replace(" and ", " ")), index);
                }
            }
        }
        let total = active.iter().filter(|a| **a).count();
        Game {
            found: vec![false; countries.len()],
            active,
            last_found: None,
            found_count: 0,
            total,
            input: String::new(),
            message: String::new(),
            mode,
            answers,
            started: Instant::now(),
            ended: None,
        }
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.ended.map(|(outcome, _)| outcome)
    }

    pub fn is_over(&self) -> bool {
        self.ended.is_some()
    }

    /// Time played so far (frozen once the game ends).
    pub fn elapsed(&self) -> Duration {
        match self.ended {
            Some((_, elapsed)) => elapsed,
            None => self.started.elapsed(),
        }
    }

    /// Time left in countdown mode.
    pub fn remaining(&self) -> Option<Duration> {
        match self.mode {
            TimerMode::CountUp => None,
            TimerMode::Countdown(limit) => Some(limit.saturating_sub(self.elapsed())),
        }
    }

    /// End the game if the countdown ran out. Returns true if it just ended.
    pub fn tick(&mut self) -> bool {
        if self.ended.is_none()
            && let TimerMode::Countdown(limit) = self.mode
            && self.started.elapsed() >= limit
        {
            self.ended = Some((Outcome::TimeUp, limit));
            self.message.clear();
            return true;
        }
        false
    }

    pub fn give_up(&mut self) {
        if self.ended.is_none() {
            self.ended = Some((Outcome::GaveUp, self.started.elapsed()));
            self.message.clear();
        }
    }

    pub fn push_char(&mut self, ch: char, countries: &[Country]) -> Option<usize> {
        self.input.push(ch);
        self.check(false, countries)
    }

    pub fn backspace(&mut self) {
        self.input.pop();
        self.message.clear();
    }

    pub fn clear_input(&mut self) {
        self.input.clear();
        self.message.clear();
    }

    /// Enter: accept an exact match that auto-accept held back.
    pub fn submit(&mut self, countries: &[Country]) -> Option<usize> {
        self.check(true, countries)
    }

    /// Accept the typed text if it names a country not yet found. Returns the
    /// index of the newly found country.
    fn check(&mut self, forced: bool, countries: &[Country]) -> Option<usize> {
        self.message.clear();
        if self.ended.is_some() {
            return None;
        }
        let typed = normalize(&self.input);
        let &index = self.answers.get(&typed)?;
        if self.found[index] {
            self.message = format!("Already named {}", countries[index].name);
            return None;
        }
        // Short abbreviations that begin another unfound country's name wait
        // for Enter, so typing "Ukraine" does not score "UK" on the way.
        if !forced && typed.len() <= 3 && self.begins_other_answer(&typed, index) {
            self.message = format!("Enter for {}", countries[index].name);
            return None;
        }
        self.found[index] = true;
        self.found_count += 1;
        self.last_found = Some(index);
        self.input.clear();
        self.message = countries[index].name.clone();
        if self.found_count == self.total {
            self.ended = Some((Outcome::Won, self.started.elapsed()));
        }
        Some(index)
    }

    fn begins_other_answer(&self, typed: &str, index: usize) -> bool {
        self.answers.iter().any(|(answer, &other)| {
            other != index
                && !self.found[other]
                && answer.len() > typed.len()
                && answer.starts_with(typed)
        })
    }

    /// Mark a country found without typing it (used by `--snapshot`).
    pub fn mark_found(&mut self, index: usize) {
        if self.active[index] && !self.found[index] {
            self.found[index] = true;
            self.found_count += 1;
            self.last_found = Some(index);
        }
    }
}

pub fn format_time(duration: Duration) -> String {
    let secs = duration.as_secs();
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{:02}:{:02}", secs / 60, secs % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data;

    fn game() -> (Vec<Country>, Game) {
        let countries = data::load();
        let active = vec![true; countries.len()];
        let game = Game::new(&countries, active, TimerMode::CountUp);
        (countries, game)
    }

    fn type_text(game: &mut Game, countries: &[Country], text: &str) -> Vec<String> {
        let mut found = Vec::new();
        for ch in text.chars() {
            if let Some(i) = game.push_char(ch, countries) {
                found.push(countries[i].code.clone());
            }
        }
        found
    }

    #[test]
    fn normalizes() {
        assert_eq!(normalize("South Korea"), "southkorea");
        assert_eq!(normalize("Côte d'Ivoire"), "cotedivoire");
        assert_eq!(normalize("Guinea-Bissau"), "guineabissau");
        assert_eq!(normalize("São Tomé and Príncipe"), "saotomeandprincipe");
    }

    #[test]
    fn every_country_has_a_unique_answer() {
        let (countries, game) = game();
        assert_eq!(countries.len(), 197);
        for (i, country) in countries.iter().enumerate() {
            assert_eq!(game.answers.get(&normalize(&country.name)), Some(&i));
            for alias in &country.aliases {
                assert_eq!(game.answers.get(&normalize(alias)), Some(&i), "{alias}");
            }
        }
    }

    #[test]
    fn auto_accepts_ignoring_spaces_and_case() {
        let (countries, mut game) = game();
        assert_eq!(type_text(&mut game, &countries, "southKOREA"), ["KOR"]);
        assert_eq!(game.input, "");
        assert_eq!(type_text(&mut game, &countries, "cote d'ivoire"), ["CIV"]);
        assert_eq!(type_text(&mut game, &countries, "antigua & barbuda"), ["ATG"]);
        assert_eq!(game.found_count, 3);
    }

    #[test]
    fn requires_correct_spelling() {
        let (countries, mut game) = game();
        assert!(type_text(&mut game, &countries, "kazakstan").is_empty());
        assert_eq!(game.found_count, 0);
    }

    #[test]
    fn ukraine_does_not_score_uk() {
        let (countries, mut game) = game();
        assert_eq!(type_text(&mut game, &countries, "ukraine"), ["UKR"]);
        // With Ukraine found, "uk" is no longer ambiguous.
        assert_eq!(type_text(&mut game, &countries, "uk"), ["GBR"]);
    }

    #[test]
    fn enter_accepts_held_back_abbreviation() {
        let (countries, mut game) = game();
        assert!(type_text(&mut game, &countries, "uk").is_empty());
        let found = game.submit(&countries).map(|i| countries[i].code.clone());
        assert_eq!(found.as_deref(), Some("GBR"));
    }

    #[test]
    fn longer_name_still_reachable_after_prefix() {
        let (countries, mut game) = game();
        assert_eq!(type_text(&mut game, &countries, "guinea"), ["GIN"]);
        assert_eq!(type_text(&mut game, &countries, "guinea-bissau"), ["GNB"]);
        assert_eq!(type_text(&mut game, &countries, "niger"), ["NER"]);
        assert_eq!(type_text(&mut game, &countries, "nigeria"), ["NGA"]);
    }

    #[test]
    fn inactive_countries_are_not_answers() {
        let countries = data::load();
        let active: Vec<bool> = countries.iter().map(|c| c.code != "PSX").collect();
        let mut game = Game::new(&countries, active, TimerMode::CountUp);
        assert_eq!(game.total, 196);
        assert!(type_text(&mut game, &countries, "palestine").is_empty());
    }

    #[test]
    fn wins_when_all_found() {
        let (countries, mut game) = game();
        for country in &countries {
            type_text(&mut game, &countries, &country.name);
            game.submit(&countries);
            // "Antigua" scores before "and Barbuda" is typed; drop the rest.
            game.clear_input();
        }
        assert_eq!(game.found_count, 197);
        assert!(game.outcome() == Some(Outcome::Won));
    }
}
