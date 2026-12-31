//! Čtení a zápis položky `VTODO` ve formátu iCalendar (RFC 5545) jen v rozsahu, který potřebuje
//! synchronizace úkolů. Položka se drží jako rozvinuté řádky původního textu a mění se jen
//! vlastnosti, které Samar zná, takže čas, upozornění, popis a neznámé vlastnosti ze služby
//! zůstanou zachované.

/// Nejdelší řádek v oktetech, než se zalomí (RFC 5545, 3.1).
const FOLD_AT: usize = 75;

/// Kalendářový objekt s jedním úkolem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Todo {
    /// Rozvinuté řádky celého objektu (`BEGIN:VCALENDAR` až `END:VCALENDAR`).
    lines: Vec<String>,
    /// První řádek za `BEGIN:VTODO`.
    start: usize,
    /// Řádek `END:VTODO`.
    end: usize,
}

/// Vlastnost na jednom řádku: parametry (bez úvodního středníku) a hodnota.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Property {
    pub params: String,
    pub value: String,
}

impl Todo {
    /// Nový prázdný úkol. `stamp` je čas UTC ve tvaru `RRRRMMDDTHHMMSSZ`.
    pub fn new(uid: &str, stamp: &str) -> Self {
        let lines: Vec<String> = [
            "BEGIN:VCALENDAR".to_owned(),
            "VERSION:2.0".to_owned(),
            "PRODID:-//Samar//CalDAV//CS".to_owned(),
            "BEGIN:VTODO".to_owned(),
            format!("UID:{}", escape(uid)),
            format!("DTSTAMP:{stamp}"),
            format!("CREATED:{stamp}"),
            "END:VTODO".to_owned(),
            "END:VCALENDAR".to_owned(),
        ]
        .into();
        Self {
            start: 4,
            end: lines.len() - 2,
            lines,
        }
    }

    /// Rozebere text ze služby; `None`, když v něm úkol není.
    pub fn parse(text: &str) -> Option<Self> {
        let lines = unfold(text);
        let begin = lines.iter().position(|l| is_marker(l, "BEGIN", "VTODO"))?;
        let end = begin
            + lines[begin..]
                .iter()
                .position(|l| is_marker(l, "END", "VTODO"))?;
        Some(Self {
            lines,
            start: begin + 1,
            end,
        })
    }

    /// Index řádku vlastnosti `name` přímo v úkolu (ne ve vnořeném `VALARM`).
    fn find(&self, name: &str) -> Option<usize> {
        let mut depth = 0usize;
        for (n, line) in self.lines[self.start..self.end].iter().enumerate() {
            let (key, _, _) = split(line);
            if key.eq_ignore_ascii_case("BEGIN") {
                depth += 1;
            } else if key.eq_ignore_ascii_case("END") {
                depth = depth.saturating_sub(1);
            } else if depth == 0 && key.eq_ignore_ascii_case(name) {
                return Some(self.start + n);
            }
        }
        None
    }

    /// Vlastnost `name` s hodnotou tak, jak je v souboru (bez odstranění zpětných lomítek).
    pub fn get(&self, name: &str) -> Option<Property> {
        let (_, params, value) = split(self.lines.get(self.find(name)?)?);
        Some(Property {
            params: params.to_owned(),
            value: value.to_owned(),
        })
    }

    /// Textová hodnota vlastnosti se zrušenými zpětnými lomítky.
    pub fn text(&self, name: &str) -> Option<String> {
        self.get(name).map(|p| unescape(&p.value))
    }

    /// Nastaví vlastnost; existující řádek přepíše na místě, jinak ji přidá na konec úkolu.
    pub fn set(&mut self, name: &str, params: &str, value: &str) {
        let line = match params {
            "" => format!("{name}:{value}"),
            _ => format!("{name};{params}:{value}"),
        };
        match self.find(name) {
            Some(at) => self.lines[at] = line,
            None => {
                self.lines.insert(self.end, line);
                self.end += 1;
            }
        }
    }

    /// Nastaví textovou vlastnost (hodnota se opatří zpětnými lomítky), parametry zachová.
    pub fn set_text(&mut self, name: &str, value: &str) {
        let params = self.get(name).map(|p| p.params).unwrap_or_default();
        self.set(name, &params, &escape(value));
    }

    /// Odebere vlastnost; vrací, jestli tam byla.
    pub fn remove(&mut self, name: &str) -> bool {
        let Some(at) = self.find(name) else {
            return false;
        };
        self.lines.remove(at);
        self.end -= 1;
        true
    }

    /// Text pro odeslání: řádky zalomené po 75 oktetech a ukončené `CRLF`.
    pub fn render(&self) -> String {
        let mut out = String::new();
        for line in &self.lines {
            fold(line, &mut out);
        }
        out
    }
}

fn is_marker(line: &str, key: &str, component: &str) -> bool {
    let (name, _, value) = split(line);
    name.eq_ignore_ascii_case(key) && value.trim().eq_ignore_ascii_case(component)
}

/// Spojí pokračovací řádky (začínají mezerou nebo tabulátorem) a vynechá prázdné.
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = raw.strip_prefix([' ', '\t'])
            && let Some(last) = lines.last_mut()
        {
            last.push_str(rest);
            continue;
        }
        if !raw.is_empty() {
            lines.push(raw.to_owned());
        }
    }
    lines
}

/// Rozdělí řádek na název, parametry a hodnotu. Dvojtečka uvnitř uvozovek v parametru
/// (`TZID="Europe/Prague"`, `ALTREP="http://…"`) hodnotu nezačíná.
fn split(line: &str) -> (&str, &str, &str) {
    let mut quoted = false;
    let mut colon = line.len();
    for (at, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ':' if !quoted => {
                colon = at;
                break;
            }
            _ => {}
        }
    }
    let head = &line[..colon];
    let value = line.get(colon + 1..).unwrap_or_default();
    match head.split_once(';') {
        Some((name, params)) => (name, params, value),
        None => (head, "", value),
    }
}

fn fold(line: &str, out: &mut String) {
    let mut width = 0;
    for c in line.chars() {
        if width + c.len_utf8() > FOLD_AT {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += c.len_utf8();
    }
    out.push_str("\r\n");
}

/// Zpětná lomítka pro textovou hodnotu (RFC 5545, 3.3.11).
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

/// Zruší zpětná lomítka v textové hodnotě.
pub fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push('\n'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// Datum `RRRR-MM-DD` z hodnoty `DATE` nebo `DATE-TIME` (bere se datum tak, jak je zapsané,
/// bez převodu mezi časovými pásmy).
pub fn date_of(value: &str) -> Option<String> {
    let digits = value.get(..8)?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(format!(
        "{}-{}-{}",
        &digits[..4],
        &digits[4..6],
        &digits[6..8]
    ))
}

/// Osm číslic `RRRRMMDD` z data `RRRR-MM-DD`; `None` u neplatného tvaru.
pub fn compact(date: &str) -> Option<String> {
    let bytes = date.as_bytes();
    let shape = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(n, b)| matches!(n, 4 | 7) || b.is_ascii_digit());
    shape.then(|| date.replace('-', ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//Tasks//EN\r\n\
        BEGIN:VTODO\r\nUID:abc-1\r\nSUMMARY:Koupit ml\r\n \u{e9}ko\\, chleba\r\n\
        DUE;TZID=\"Europe/Prague\":20270105T180000\r\nX-APPLE-SORT-ORDER:5\r\n\
        BEGIN:VALARM\r\nACTION:DISPLAY\r\nDESCRIPTION:Pozor\r\nTRIGGER:-PT15M\r\nEND:VALARM\r\n\
        END:VTODO\r\nEND:VCALENDAR\r\n";

    #[test]
    fn folded_lines_and_escapes_are_read() {
        let todo = Todo::parse(SERVER).unwrap();
        assert_eq!(
            todo.text("SUMMARY").as_deref(),
            Some("Koupit ml\u{e9}ko, chleba")
        );
        assert_eq!(todo.text("uid").as_deref(), Some("abc-1"));
    }

    #[test]
    fn a_colon_inside_a_quoted_parameter_does_not_start_the_value() {
        let todo = Todo::parse(SERVER).unwrap();
        let due = todo.get("DUE").unwrap();
        assert_eq!(due.params, "TZID=\"Europe/Prague\"");
        assert_eq!(due.value, "20270105T180000");
        assert_eq!(date_of(&due.value).as_deref(), Some("2027-01-05"));
    }

    #[test]
    fn properties_of_a_nested_alarm_are_not_the_tasks() {
        let mut todo = Todo::parse(SERVER).unwrap();
        assert_eq!(todo.get("DESCRIPTION"), None);
        todo.set_text("DESCRIPTION", "Moje");
        let text = todo.render();
        assert!(text.contains("DESCRIPTION:Pozor\r\n"));
        assert!(text.contains("DESCRIPTION:Moje\r\nEND:VTODO"));
    }

    #[test]
    fn unknown_properties_survive_a_change() {
        let mut todo = Todo::parse(SERVER).unwrap();
        todo.set_text("SUMMARY", "Nov\u{fd}; n\u{e1}zev");
        assert!(todo.remove("DUE"));
        assert!(!todo.remove("DUE"));
        let text = todo.render();
        assert!(text.contains("X-APPLE-SORT-ORDER:5\r\n"));
        assert!(text.contains("TRIGGER:-PT15M\r\n"));
        assert!(text.contains("SUMMARY:Nov\u{fd}\\; n\u{e1}zev\r\n"));
        assert!(!text.contains("DUE"));
        assert_eq!(Todo::parse(&text).unwrap(), todo);
    }

    #[test]
    fn long_lines_are_folded_on_character_boundaries_and_read_back() {
        let mut todo = Todo::new("u1", "20261230T120000Z");
        let long = "\u{17e}lu\u{165}ou\u{10d}k\u{fd} k\u{16f}\u{148} ".repeat(12);
        todo.set_text("SUMMARY", long.trim());
        let text = todo.render();
        assert!(text.split("\r\n").all(|line| line.len() <= FOLD_AT));
        let back = Todo::parse(&text).unwrap();
        assert_eq!(back.text("SUMMARY").as_deref(), Some(long.trim()));
    }

    #[test]
    fn a_new_task_has_the_required_properties() {
        let text = Todo::new("u1", "20261230T120000Z").render();
        assert!(text.starts_with("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:"));
        assert!(text.contains("BEGIN:VTODO\r\nUID:u1\r\nDTSTAMP:20261230T120000Z\r\n"));
        assert!(text.ends_with("END:VTODO\r\nEND:VCALENDAR\r\n"));
    }

    #[test]
    fn text_without_a_task_is_refused() {
        assert_eq!(
            Todo::parse("BEGIN:VCALENDAR\nBEGIN:VEVENT\nEND:VEVENT\nEND:VCALENDAR"),
            None
        );
        assert_eq!(Todo::parse(""), None);
    }

    #[test]
    fn dates_convert_both_ways_and_refuse_other_shapes() {
        assert_eq!(compact("2027-01-05").as_deref(), Some("20270105"));
        assert_eq!(compact("5. 1. 2027"), None);
        assert_eq!(compact("2027-1-5"), None);
        assert_eq!(date_of("20270105").as_deref(), Some("2027-01-05"));
        assert_eq!(date_of("zitra"), None);
    }
}
