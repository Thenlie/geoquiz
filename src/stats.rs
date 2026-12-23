//! Saved game history: best times and most-often-missed countries.

use crate::data::Country;
use crate::game::format_time;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone)]
pub struct Record {
    /// Region quiz name, or empty for the whole world.
    #[serde(default)]
    pub region: String,
    /// Unix time the game ended.
    pub ended_at: u64,
    /// "countup" or "countdown".
    pub mode: String,
    /// Countdown limit in seconds (0 for count-up).
    pub limit_secs: u64,
    /// "won", "gave-up" or "time-up".
    pub outcome: String,
    pub found: usize,
    pub total: usize,
    pub secs: u64,
    /// Codes of the countries not named.
    pub missed: Vec<String>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Stats {
    pub games: Vec<Record>,
}

fn path() -> Option<PathBuf> {
    let base = match std::env::var_os("XDG_DATA_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => PathBuf::from(std::env::var_os("HOME")?).join(".local/share"),
    };
    Some(base.join("geoquiz/stats.json"))
}

impl Stats {
    /// Load saved stats. A missing file is an empty history; an unreadable
    /// one is an error so it is never silently overwritten.
    pub fn load() -> Result<Self, String> {
        let Some(path) = path() else {
            return Ok(Stats::default());
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| format!("cannot read {}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Stats::default()),
            Err(e) => Err(format!("cannot read {}: {e}", path.display())),
        }
    }

    pub fn save(&self) -> Result<(), String> {
        let path = path().ok_or("HOME is not set")?;
        let dir = path.parent().ok_or("bad stats path")?;
        std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        // Write to a temp file then rename, so a crash cannot truncate history.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("cannot write {}: {e}", path.display()))
    }

    /// Fastest completed game for `region` ("" = world) with `total` countries.
    pub fn best_time(&self, region: &str, total: usize) -> Option<Duration> {
        self.games
            .iter()
            .filter(|g| g.outcome == "won" && g.region == region && g.total == total)
            .map(|g| Duration::from_secs(g.secs))
            .min()
    }

    /// (code, times missed), most missed first.
    pub fn most_missed(&self) -> Vec<(String, usize)> {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for game in &self.games {
            for code in &game.missed {
                *counts.entry(code).or_default() += 1;
            }
        }
        let mut list: Vec<(String, usize)> =
            counts.into_iter().map(|(c, n)| (c.to_string(), n)).collect();
        list.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        list
    }

    pub fn print(&self, countries: &[Country]) {
        if self.games.is_empty() {
            println!("No games played yet.");
            return;
        }
        let won = self.games.iter().filter(|g| g.outcome == "won").count();
        println!("Games played: {}   completed: {won}", self.games.len());
        let mut quizzes: Vec<(&str, usize)> = self
            .games
            .iter()
            .filter(|g| g.outcome == "won")
            .map(|g| (g.region.as_str(), g.total))
            .collect();
        quizzes.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        quizzes.dedup();
        for (region, total) in quizzes {
            if let Some(best) = self.best_time(region, total) {
                let name = quiz_name(region);
                println!("Best time ({name}, {total} countries): {}", format_time(best));
            }
        }

        let missed = self.most_missed();
        if !missed.is_empty() {
            println!("\nMost often missed:");
            for (code, count) in missed.iter().take(15) {
                let name = countries
                    .iter()
                    .find(|c| &c.code == code)
                    .map_or(code.as_str(), |c| c.name.as_str());
                println!("  {count:>3}x  {name}");
            }
        }

        println!("\nRecent games:");
        for game in self.games.iter().rev().take(10) {
            let mode = if game.mode == "countdown" {
                format!("countdown {}", format_time(Duration::from_secs(game.limit_secs)))
            } else {
                "count-up".to_string()
            };
            println!(
                "  {}  {:<13}  {:>3}/{:<3}  {:>8}  {:<8}  {mode}",
                format_date(game.ended_at),
                quiz_name(&game.region),
                game.found,
                game.total,
                format_time(Duration::from_secs(game.secs)),
                game.outcome,
            );
        }
    }
}

fn quiz_name(region: &str) -> &str {
    if region.is_empty() { "World" } else { region }
}

/// Unix time -> "YYYY-MM-DD" (UTC).
fn format_date(unix: u64) -> String {
    // Civil-from-days, Howard Hinnant's algorithm.
    let days = (unix / 86400) as i64 + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_dates() {
        assert_eq!(format_date(0), "1970-01-01");
        assert_eq!(format_date(1_798_000_000), "2026-12-23");
        assert_eq!(format_date(951_782_400), "2000-02-29");
    }
}
