//! Anotace uložené v Markdownu: poznámka `<soubor>.anotace.md` vedle dokumentu.
//!
//! ```markdown
//! ---
//! anotace: Kniha.pdf
//! ---
//! # Anotace: Kniha.pdf
//!
//! ## Strana 3
//!
//! > Citace z textu (volitelná)
//!
//! Můj komentář.
//!
//! ---
//! ```
//!
//! Poznámka je obyčejný Markdown, jde ji číst, hledat a upravovat i bez čtečky.

/// Kam v dokumentu anotace patří.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Location {
    /// Strana PDF (od 1).
    Page(u32),
    /// Kapitola EPUBu (od 1).
    Chapter(u32),
}

impl Location {
    fn heading(self) -> String {
        match self {
            Location::Page(n) => format!("Strana {n}"),
            Location::Chapter(n) => format!("Kapitola {n}"),
        }
    }

    fn parse(heading: &str) -> Option<Self> {
        let heading = heading.trim();
        let number = |prefix: &str| {
            heading
                .strip_prefix(prefix)?
                .split_whitespace()
                .next()?
                .trim_end_matches([':', '.'])
                .parse::<u32>()
                .ok()
        };
        number("Strana ")
            .map(Location::Page)
            .or_else(|| number("Kapitola ").map(Location::Chapter))
    }
}

/// Jedna anotace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Annotation {
    pub location: Location,
    /// Zvýrazněný úryvek (může být prázdný).
    pub quote: String,
    pub comment: String,
}

/// Cesta poznámky s anotacemi k dokumentu: `Knihy/Rust.pdf` → `Knihy/Rust.pdf.anotace.md`.
pub fn annotations_path(document: &str) -> String {
    format!("{document}.anotace.md")
}

/// Anotace jednoho dokumentu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Annotations {
    entries: Vec<Annotation>,
}

impl Annotations {
    pub fn entries(&self) -> &[Annotation] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Anotace na dané straně nebo v dané kapitole.
    pub fn at(&self, location: Location) -> impl Iterator<Item = (usize, &Annotation)> {
        self.entries
            .iter()
            .enumerate()
            .filter(move |(_, a)| a.location == location)
    }

    pub fn add(&mut self, location: Location, quote: &str, comment: &str) {
        self.entries.push(Annotation {
            location,
            quote: quote.trim().to_owned(),
            comment: comment.trim().to_owned(),
        });
    }

    pub fn remove(&mut self, index: usize) -> bool {
        if index < self.entries.len() {
            self.entries.remove(index);
            true
        } else {
            false
        }
    }

    /// Přečte poznámku s anotacemi; co se nepozná, se přeskočí.
    pub fn parse(text: &str) -> Self {
        let body = match text.strip_prefix("---\n") {
            Some(rest) => rest.split_once("\n---\n").map_or(rest, |(_, body)| body),
            None => text,
        };
        let mut entries = Vec::new();
        let mut location: Option<Location> = None;
        let mut quote: Vec<&str> = Vec::new();
        let mut comment: Vec<&str> = Vec::new();
        let mut flush =
            |location: Option<Location>, quote: &mut Vec<&str>, comment: &mut Vec<&str>| {
                if let Some(location) = location
                    && (!quote.is_empty() || comment.iter().any(|l| !l.trim().is_empty()))
                {
                    entries.push(Annotation {
                        location,
                        quote: quote.join("\n").trim().to_owned(),
                        comment: comment.join("\n").trim().to_owned(),
                    });
                }
                quote.clear();
                comment.clear();
            };
        for line in body.lines() {
            if let Some(heading) = line.strip_prefix("## ") {
                flush(location, &mut quote, &mut comment);
                location = Location::parse(heading);
            } else if line.starts_with("# ") {
                flush(location, &mut quote, &mut comment);
                location = None;
            } else if line.trim() == "---" {
                flush(location, &mut quote, &mut comment);
            } else if let Some(rest) = line.strip_prefix('>') {
                quote.push(rest.strip_prefix(' ').unwrap_or(rest));
            } else {
                comment.push(line);
            }
        }
        flush(location, &mut quote, &mut comment);
        Self { entries }
    }

    /// Zapíše poznámku (anotace řazené podle místa v dokumentu, v rámci místa stabilně).
    pub fn render(&self, document: &str) -> String {
        let name = document.rsplit('/').next().unwrap_or(document);
        let mut out = format!("---\nanotace: {name}\n---\n# Anotace: {name}\n");
        let mut sorted: Vec<&Annotation> = self.entries.iter().collect();
        sorted.sort_by_key(|a| a.location);
        let mut current = None;
        for annotation in sorted {
            if current != Some(annotation.location) {
                out.push_str(&format!("\n## {}\n", annotation.location.heading()));
                current = Some(annotation.location);
            }
            out.push('\n');
            for line in annotation.quote.lines() {
                out.push_str(&format!("> {line}\n"));
            }
            if !annotation.quote.is_empty() && !annotation.comment.is_empty() {
                out.push('\n');
            }
            if !annotation.comment.is_empty() {
                out.push_str(&annotation.comment);
                out.push('\n');
            }
            out.push_str("\n---\n");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_markdown() {
        let mut notes = Annotations::default();
        notes.add(
            Location::Page(3),
            "Důležitá věta\ns pokračováním",
            "Zkontrolovat.",
        );
        notes.add(Location::Page(1), "", "Jen poznámka ke straně.");
        notes.add(Location::Chapter(2), "citace", "");
        notes.add(Location::Page(3), "", "Druhá na stejné straně.");
        let text = notes.render("Knihy/Rust.pdf");
        assert!(text.starts_with("---\nanotace: Rust.pdf\n---\n# Anotace: Rust.pdf\n"));
        // Řazení podle místa: strana 1, strana 3 (dvě, ve stejném pořadí), kapitola 2.
        let again = Annotations::parse(&text);
        let places: Vec<Location> = again.entries().iter().map(|a| a.location).collect();
        assert_eq!(
            places,
            [
                Location::Page(1),
                Location::Page(3),
                Location::Page(3),
                Location::Chapter(2)
            ]
        );
        assert_eq!(again.entries()[1].quote, "Důležitá věta\ns pokračováním");
        assert_eq!(again.entries()[1].comment, "Zkontrolovat.");
        assert_eq!(again.entries()[2].comment, "Druhá na stejné straně.");
        assert_eq!(again.entries()[3].quote, "citace");
        // Druhé uložení je beze změny.
        assert_eq!(again.render("Knihy/Rust.pdf"), text);
    }

    #[test]
    fn hand_written_notes_are_read() {
        let text = "# Moje poznámky\n\nvolný text\n\n## Strana 12\n> citát\nkomentář pod ním\n\n## Něco jiného\nignorováno\n\n## Kapitola 4: Název\nbez citátu\n";
        let notes = Annotations::parse(text);
        assert_eq!(notes.len(), 2);
        assert_eq!(notes.entries()[0].location, Location::Page(12));
        assert_eq!(notes.entries()[0].quote, "citát");
        assert_eq!(notes.entries()[0].comment, "komentář pod ním");
        assert_eq!(notes.entries()[1].location, Location::Chapter(4));
    }

    #[test]
    fn adds_and_removes() {
        let mut notes = Annotations::default();
        notes.add(Location::Page(2), " a ", " b ");
        assert_eq!(notes.at(Location::Page(2)).count(), 1);
        assert_eq!(notes.at(Location::Page(3)).count(), 0);
        assert!(notes.remove(0));
        assert!(!notes.remove(0));
        assert!(notes.is_empty());
        assert!(Annotations::parse("").is_empty());
    }

    #[test]
    fn builds_the_note_path() {
        assert_eq!(
            annotations_path("Knihy/Rust.pdf"),
            "Knihy/Rust.pdf.anotace.md"
        );
    }
}
