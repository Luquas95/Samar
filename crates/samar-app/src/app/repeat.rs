//! Opakování úkolu v dialogu: české předvolby a pravidlo psané česky. Do souboru se vždy zapíše
//! anglická syntaxe pluginu Tasks (`every week`), kterou čtou i ostatní aplikace.

use samar_core::fold_text;
use samar_md::Recurrence;

/// Volba opakování v rozbalovacím seznamu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RepeatChoice {
    Never,
    Daily,
    Workdays,
    Weekly,
    Fortnightly,
    Monthly,
    Yearly,
    Custom,
}

impl RepeatChoice {
    pub(super) const ALL: [Self; 8] = [
        Self::Never,
        Self::Daily,
        Self::Workdays,
        Self::Weekly,
        Self::Fortnightly,
        Self::Monthly,
        Self::Yearly,
        Self::Custom,
    ];

    /// Pravidlo předvolby; „nikdy“ a „vlastní“ žádné nemají.
    pub(super) fn rule(self) -> Option<&'static str> {
        match self {
            Self::Never | Self::Custom => None,
            Self::Daily => Some("every day"),
            Self::Workdays => Some("every weekday"),
            Self::Weekly => Some("every week"),
            Self::Fortnightly => Some("every 2 weeks"),
            Self::Monthly => Some("every month"),
            Self::Yearly => Some("every year"),
        }
    }

    /// Předvolba, která odpovídá zapsanému pravidlu.
    pub(super) fn of(rule: Option<&str>) -> Self {
        let rule = rule.map(str::trim).unwrap_or_default();
        if rule.is_empty() {
            return Self::Never;
        }
        let parsed = Recurrence::parse(rule);
        Self::ALL
            .into_iter()
            .find(|choice| {
                parsed.is_some()
                    && choice
                        .rule()
                        .is_some_and(|r| Recurrence::parse(r) == parsed)
            })
            .unwrap_or(Self::Custom)
    }
}

impl std::fmt::Display for RepeatChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Never => "Nikdy",
            Self::Daily => "Každý den",
            Self::Workdays => "Každý pracovní den",
            Self::Weekly => "Každý týden",
            Self::Fortnightly => "Každé 2 týdny",
            Self::Monthly => "Každý měsíc",
            Self::Yearly => "Každý rok",
            Self::Custom => "Vlastní…",
        })
    }
}

/// Pravidlo pro zápis do souboru: anglické zůstane, jak je napsané, české se převede
/// („kazdy 3 dny“ → `every 3 days`). `None` = pravidlo neznám.
pub(super) fn to_rule(text: &str) -> Option<String> {
    let text = text.trim();
    if Recurrence::parse(text).is_some() {
        return Some(text.to_owned());
    }
    let rule = from_czech(text)?;
    Recurrence::parse(&rule).is_some().then_some(rule)
}

fn from_czech(text: &str) -> Option<String> {
    let folded = fold_text(text).replace(',', " ");
    let mut words: Vec<&str> = folded.split_whitespace().collect();
    let when_done = ["dokonceni", "splneni", "hotovo"]
        .iter()
        .any(|done| words.ends_with(&["po", done]));
    if when_done {
        words.truncate(words.len() - 2);
    }
    let rule = match words.as_slice() {
        ["denne"] => "every day".to_owned(),
        ["tydne"] => "every week".to_owned(),
        ["mesicne"] => "every month".to_owned(),
        ["rocne"] => "every year".to_owned(),
        [
            "kazdy" | "kazda" | "kazde" | "kazdou" | "kazdych",
            rest @ ..,
        ] => every(rest)?,
        _ => return None,
    };
    Some(if when_done {
        format!("{rule} when done")
    } else {
        rule
    })
}

/// Zbytek pravidla za „každý“: počet a jednotka, nebo dny v týdnu.
fn every(words: &[&str]) -> Option<String> {
    let (count, rest) = match words {
        ["druhy" | "druhe" | "druhou" | "druha", rest @ ..] => (2, rest),
        [first, rest @ ..] => match first.parse::<u32>() {
            Ok(count) => (count, rest),
            Err(_) => (1, words),
        },
        [] => return None,
    };
    let unit = match rest {
        ["den" | "dny" | "dni" | "dnu"] => "day",
        ["pracovni" | "vsedni", "den"] if count == 1 => "weekday",
        ["tyden" | "tydny" | "tydnu"] => "week",
        ["mesic" | "mesice" | "mesicu"] => "month",
        ["rok" | "roky" | "roku" | "let"] => "year",
        days => {
            let days: Vec<&str> = days
                .iter()
                .filter(|word| **word != "a")
                .map(|word| weekday(word))
                .collect::<Option<_>>()?;
            if days.is_empty() {
                return None;
            }
            let names = days.join(", ");
            return Some(match (count, days.len()) {
                (1, 1) => format!("every {names}"),
                (1, _) => format!("every week on {names}"),
                _ => format!("every {count} weeks on {names}"),
            });
        }
    };
    Some(if count == 1 {
        format!("every {unit}")
    } else {
        format!("every {count} {unit}s")
    })
}

fn weekday(word: &str) -> Option<&'static str> {
    Some(match word {
        "pondeli" => "Monday",
        "utery" => "Tuesday",
        "streda" | "stredu" => "Wednesday",
        "ctvrtek" => "Thursday",
        "patek" => "Friday",
        "sobota" | "sobotu" => "Saturday",
        "nedele" | "nedeli" => "Sunday",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn czech_rules_become_the_tasks_syntax() {
        for (czech, rule) in [
            ("každý den", "every day"),
            ("Kazdy 3 dny", "every 3 days"),
            ("každý druhý den", "every 2 days"),
            ("každý pracovní den", "every weekday"),
            ("každý týden", "every week"),
            ("každé 2 týdny", "every 2 weeks"),
            ("každý měsíc", "every month"),
            ("každých 6 měsíců", "every 6 months"),
            ("ročně", "every year"),
            ("každý týden po dokončení", "every week when done"),
            ("každé pondělí", "every Monday"),
            ("každé úterý a čtvrtek", "every week on Tuesday, Thursday"),
            // Anglická syntaxe zůstane, jak je.
            ("every month on the 1st", "every month on the 1st"),
        ] {
            assert_eq!(to_rule(czech).as_deref(), Some(rule), "{czech}");
        }
        for wrong in ["", "každý", "každý 0 dny", "někdy", "každý třetí úplněk"] {
            assert_eq!(to_rule(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_written_rule_selects_its_choice() {
        for choice in RepeatChoice::ALL {
            if let Some(rule) = choice.rule() {
                assert_eq!(RepeatChoice::of(Some(rule)), choice);
            }
        }
        assert_eq!(RepeatChoice::of(None), RepeatChoice::Never);
        assert_eq!(RepeatChoice::of(Some("every 3 days")), RepeatChoice::Custom);
        assert_eq!(RepeatChoice::of(Some("nesmysl")), RepeatChoice::Custom);
    }
}
