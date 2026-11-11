//! Vzorce v tabulkách ve stylu pluginu Advanced Tables (org-mode): řádek
//! `<!-- TBLFM: $3=$1*$2 -->` hned pod tabulkou, více vzorců oddělených `::`.
//!
//! - Řádky: `@1` je záhlaví, `@2` první řádek těla (oddělovač se nepočítá), `@>` poslední,
//!   `@<` první, `@-1` a `@+1` relativně k počítané buňce.
//! - Sloupce: `$1`, `$>` poslední, `$<` první, `$-1` a `$+1` relativně.
//! - Cíl: `$3` (sloupec ve všech řádcích těla), `@4$3` (buňka), nebo rozsah `@>$2..@>$4`.
//! - Výraz: čísla, odkazy (`$1` = stejný řádek, `@2` = stejný sloupec, `@2$1`), rozsahy
//!   `@2..@-1` (jen jako argument funkce), `+ - * / ^`, závorky a funkce `sum`, `mean`
//!   (`avg`), `min`, `max`, `count`, `abs`, `round(x, místa)`, `floor`, `ceil`.
//!
//! Čísla v buňkách smějí mít mezery jako oddělovač tisíců a desetinnou čárku. Prázdná nebo
//! nečíselná buňka je ve výpočtu nula a funkce nad rozsahem ji přeskočí.

use std::fmt;

use super::Table;

/// Chyba vzorce s českým popisem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormulaError(pub String);

impl fmt::Display for FormulaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FormulaError {}

fn error<T>(message: impl Into<String>) -> Result<T, FormulaError> {
    Err(FormulaError(message.into()))
}

/// Vzorce z řádku `<!-- TBLFM: … -->`, jinak `None`.
pub fn formula_line(line: &str) -> Option<&str> {
    let inner = line
        .trim()
        .strip_prefix("<!--")?
        .strip_suffix("-->")?
        .trim()
        .strip_prefix("TBLFM:")?;
    Some(inner.trim())
}

/// Spočítá vzorce `formulas` (obsah řádků TBLFM spojený `::`) nad tabulkou `lines`
/// (`[záhlaví, oddělovač, tělo…]`) a vrátí nové zarovnané řádky tabulky.
pub fn evaluate_formulas(lines: &[&str], formulas: &str) -> Result<Vec<String>, FormulaError> {
    let Some(mut table) = Table::parse(lines) else {
        return error("Kurzor není v tabulce.");
    };
    let comma = uses_decimal_comma(&table);
    for formula in formulas
        .split("::")
        .map(str::trim)
        .filter(|f| !f.is_empty())
    {
        let Some((target, expression)) = formula.split_once('=') else {
            return error(format!("Ve vzorci „{formula}“ chybí „=“."));
        };
        let expression = parse_expression(expression)?;
        for (row, column) in targets(&table, target.trim())? {
            let value = Context {
                table: &table,
                row,
                column,
            }
            .scalar(&expression)?;
            table.rows[row][column] = format_number(value, comma);
        }
    }
    Ok(table.to_lines())
}

/// Používá tabulka desetinnou čárku (`1 234,50`)?
fn uses_decimal_comma(table: &Table) -> bool {
    table.rows.iter().flatten().any(|cell| {
        let cell = cell.trim();
        cell.contains(',') && !cell.contains('.') && parse_number(cell).is_some()
    })
}

/// Číslo z buňky: mezery (i nezlomitelné) se vynechají, čárka bez tečky je desetinná.
fn parse_number(text: &str) -> Option<f64> {
    let cleaned: String = text
        .chars()
        .filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}'))
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    let normalized = if cleaned.contains('.') {
        cleaned.replace(',', "")
    } else {
        cleaned.replace(',', ".")
    };
    normalized.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Číslo pro buňku: celé bez desetin, jinak nejvýš šest desetinných míst bez koncových nul.
fn format_number(value: f64, comma: bool) -> String {
    if !value.is_finite() {
        return "#CHYBA".to_owned();
    }
    let rounded = (value * 1e6).round() / 1e6;
    let mut text = if rounded.fract() == 0.0 {
        format!("{rounded:.0}")
    } else {
        let fixed = format!("{rounded:.6}");
        fixed.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    if text == "-0" {
        text = "0".to_owned();
    }
    if comma {
        text = text.replace('.', ",");
    }
    text
}

/// Odkaz na řádek nebo sloupec: absolutní (od 1), první, poslední, nebo relativní.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Index {
    Absolute(usize),
    First,
    Last,
    Relative(isize),
}

/// Odkaz na buňku; chybějící část znamená řádek nebo sloupec počítané buňky.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Reference {
    row: Option<Index>,
    column: Option<Index>,
}

#[derive(Debug, Clone, PartialEq)]
enum Expr {
    Number(f64),
    Cell(Reference),
    Range(Reference, Reference),
    Negate(Box<Expr>),
    Binary(char, Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
}

/// Rozloží odkaz od začátku textu (`@2$3`, `$>`, `@-1`); vrací odkaz a délku v bajtech.
fn parse_reference(text: &str) -> Result<Option<(Reference, usize)>, FormulaError> {
    let mut reference = Reference {
        row: None,
        column: None,
    };
    let mut used = 0;
    for (sigil, slot) in [('@', 0), ('$', 1)] {
        let rest = &text[used..];
        let Some(after) = rest.strip_prefix(sigil) else {
            continue;
        };
        let (index, length) = parse_index(after)
            .ok_or_else(|| FormulaError(format!("Neplatný odkaz „{rest}“ ve vzorci.")))?;
        if slot == 0 {
            reference.row = Some(index);
        } else {
            reference.column = Some(index);
        }
        used += 1 + length;
    }
    Ok((used > 0).then_some((reference, used)))
}

/// Číslo řádku nebo sloupce za `@`/`$`.
fn parse_index(text: &str) -> Option<(Index, usize)> {
    let mut chars = text.chars();
    match chars.next()? {
        '<' => Some((Index::First, 1)),
        '>' => Some((Index::Last, 1)),
        sign @ ('+' | '-') => {
            let digits = text[1..].chars().take_while(char::is_ascii_digit).count();
            let value: isize = text[1..1 + digits].parse().ok()?;
            Some((
                Index::Relative(if sign == '-' { -value } else { value }),
                1 + digits,
            ))
        }
        c if c.is_ascii_digit() => {
            let digits = text.chars().take_while(char::is_ascii_digit).count();
            let value: usize = text[..digits].parse().ok()?;
            (value > 0).then_some((Index::Absolute(value), digits))
        }
        _ => None,
    }
}

/// Nejvyšší hloubka vnoření výrazu (závorky, unární minus, mocniny); hlubší vzorec je chyba,
/// aby vzorec z poznámky nemohl přetéct zásobník.
const MAX_DEPTH: usize = 64;

/// Rozkladač výrazu (rekurzivní sestup).
struct Parser<'a> {
    text: &'a str,
    at: usize,
    depth: usize,
}

fn parse_expression(text: &str) -> Result<Expr, FormulaError> {
    let mut parser = Parser {
        text,
        at: 0,
        depth: 0,
    };
    let expr = parser.sum()?;
    parser.skip_spaces();
    if parser.at < text.len() {
        return error(format!(
            "Nečekaný znak ve vzorci „{}“: „{}“.",
            text.trim(),
            &text[parser.at..]
        ));
    }
    Ok(expr)
}

impl Parser<'_> {
    fn skip_spaces(&mut self) {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start().len();
    }

    fn peek(&mut self) -> Option<char> {
        self.skip_spaces();
        self.text[self.at..].chars().next()
    }

    fn eat(&mut self, c: char) -> bool {
        if self.peek() == Some(c) {
            self.at += c.len_utf8();
            true
        } else {
            false
        }
    }

    fn sum(&mut self) -> Result<Expr, FormulaError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return error("Vzorec je příliš hluboko vnořený.");
        }
        let result = self.sum_inner();
        self.depth -= 1;
        result
    }

    fn sum_inner(&mut self) -> Result<Expr, FormulaError> {
        let mut left = self.product()?;
        loop {
            let op = match self.peek() {
                Some(op @ ('+' | '-')) => op,
                _ => return Ok(left),
            };
            self.at += 1;
            let right = self.product()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn product(&mut self) -> Result<Expr, FormulaError> {
        let mut left = self.power()?;
        loop {
            let op = match self.peek() {
                Some(op @ ('*' | '/')) => op,
                _ => return Ok(left),
            };
            self.at += 1;
            let right = self.power()?;
            left = Expr::Binary(op, Box::new(left), Box::new(right));
        }
    }

    fn power(&mut self) -> Result<Expr, FormulaError> {
        let base = self.unary()?;
        if self.eat('^') {
            let exponent = self.nested(Self::power)?;
            return Ok(Expr::Binary('^', Box::new(base), Box::new(exponent)));
        }
        Ok(base)
    }

    fn unary(&mut self) -> Result<Expr, FormulaError> {
        if self.eat('-') {
            return Ok(Expr::Negate(Box::new(self.nested(Self::unary)?)));
        }
        if self.eat('+') {
            return self.nested(Self::unary);
        }
        self.primary()
    }

    /// Zanořené pravidlo s kontrolou hloubky.
    fn nested(
        &mut self,
        rule: fn(&mut Self) -> Result<Expr, FormulaError>,
    ) -> Result<Expr, FormulaError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return error("Vzorec je příliš hluboko vnořený.");
        }
        let result = rule(self);
        self.depth -= 1;
        result
    }

    fn primary(&mut self) -> Result<Expr, FormulaError> {
        let Some(c) = self.peek() else {
            return error("Vzorec končí příliš brzy.");
        };
        if c == '(' {
            self.at += 1;
            let inner = self.sum()?;
            if !self.eat(')') {
                return error("Ve vzorci chybí „)“.");
            }
            return Ok(inner);
        }
        if c == '@' || c == '$' {
            let (start, length) = parse_reference(&self.text[self.at..])?
                .ok_or_else(|| FormulaError("Neplatný odkaz ve vzorci.".to_owned()))?;
            self.at += length;
            if self.text[self.at..].starts_with("..") {
                self.at += 2;
                let (end, length) = parse_reference(&self.text[self.at..])?
                    .ok_or_else(|| FormulaError("Rozsahu chybí konec.".to_owned()))?;
                self.at += length;
                return Ok(Expr::Range(start, end));
            }
            return Ok(Expr::Cell(start));
        }
        if c.is_ascii_digit() || c == '.' {
            let rest = &self.text[self.at..];
            let length = rest
                .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                .unwrap_or(rest.len());
            let number = rest[..length]
                .parse::<f64>()
                .map_err(|_| FormulaError(format!("Neplatné číslo „{}“.", &rest[..length])))?;
            self.at += length;
            return Ok(Expr::Number(number));
        }
        if c.is_ascii_alphabetic() {
            let rest = &self.text[self.at..];
            let length = rest
                .find(|c: char| !c.is_ascii_alphanumeric())
                .unwrap_or(rest.len());
            let name = rest[..length].to_ascii_lowercase();
            self.at += length;
            if !self.eat('(') {
                return error(format!("Za funkcí „{name}“ chybí „(“."));
            }
            let mut args = Vec::new();
            if !self.eat(')') {
                loop {
                    args.push(self.sum()?);
                    if self.eat(')') {
                        break;
                    }
                    if !self.eat(',') {
                        return error(format!("V argumentech funkce „{name}“ chybí „,“ nebo „)“."));
                    }
                }
            }
            return Ok(Expr::Call(name, args));
        }
        error(format!("Nečekaný znak „{c}“ ve vzorci."))
    }
}

/// Buňky, do kterých vzorec zapíše výsledek (řádek a sloupec v `Table::rows`).
fn targets(table: &Table, target: &str) -> Result<Vec<(usize, usize)>, FormulaError> {
    let invalid = || FormulaError(format!("Neplatný cíl vzorce „{target}“."));
    let (start, length) = parse_reference(target)?.ok_or_else(invalid)?;
    let rest = &target[length..];
    let end = if let Some(after) = rest.strip_prefix("..") {
        let (end, length) = parse_reference(after)?.ok_or_else(invalid)?;
        if length != after.len() {
            return Err(invalid());
        }
        Some(end)
    } else if rest.is_empty() {
        None
    } else {
        return Err(invalid());
    };
    let resolve = |index: Option<Index>, len: usize| -> Result<Option<usize>, FormulaError> {
        index
            .map(|index| match index {
                Index::Absolute(n) if n <= len => Ok(n - 1),
                Index::First => Ok(0),
                Index::Last => Ok(len - 1),
                _ => Err(invalid()),
            })
            .transpose()
    };
    let rows = table.rows.len();
    let columns = table.columns();
    let first = (
        resolve(start.row, rows)?,
        resolve(start.column, columns)?.ok_or_else(invalid)?,
    );
    let mut cells = Vec::new();
    match (end, first.0) {
        (None, Some(row)) => cells.push((row, first.1)),
        // `$3`: celý sloupec v těle tabulky.
        (None, None) => cells.extend((1..rows).map(|row| (row, first.1))),
        (Some(end), Some(row)) => {
            let last_row = resolve(end.row, rows)?.unwrap_or(row);
            let last_column = resolve(end.column, columns)?.unwrap_or(first.1);
            for r in row.min(last_row)..=row.max(last_row) {
                for c in first.1.min(last_column)..=first.1.max(last_column) {
                    cells.push((r, c));
                }
            }
        }
        (Some(_), None) => return Err(invalid()),
    }
    Ok(cells)
}

/// Počítaná buňka a tabulka, ze které vzorec čte.
struct Context<'a> {
    table: &'a Table,
    row: usize,
    column: usize,
}

impl Context<'_> {
    fn resolve(
        &self,
        index: Option<Index>,
        current: usize,
        len: usize,
    ) -> Result<usize, FormulaError> {
        let out_of_table = || FormulaError("Odkaz ve vzorci míří mimo tabulku.".to_owned());
        match index {
            None => Ok(current),
            Some(Index::Absolute(n)) => (n <= len).then(|| n - 1).ok_or_else(out_of_table),
            Some(Index::First) => Ok(0),
            Some(Index::Last) => Ok(len - 1),
            Some(Index::Relative(delta)) => current
                .checked_add_signed(delta)
                .filter(|index| *index < len)
                .ok_or_else(out_of_table),
        }
    }

    fn cell(&self, reference: Reference) -> Result<(usize, usize), FormulaError> {
        Ok((
            self.resolve(reference.row, self.row, self.table.rows.len())?,
            self.resolve(reference.column, self.column, self.table.columns())?,
        ))
    }

    fn value(&self, (row, column): (usize, usize)) -> Option<f64> {
        parse_number(&self.table.rows[row][column])
    }

    /// Hodnoty výrazu: rozsah je seznam čísel (bez prázdných buněk), jinak jedno číslo.
    fn values(&self, expr: &Expr) -> Result<Vec<f64>, FormulaError> {
        if let Expr::Range(start, end) = expr {
            let (r1, c1) = self.cell(*start)?;
            let (r2, c2) = self.cell(*end)?;
            let mut out = Vec::new();
            for row in r1.min(r2)..=r1.max(r2) {
                for column in c1.min(c2)..=c1.max(c2) {
                    out.extend(self.value((row, column)));
                }
            }
            return Ok(out);
        }
        Ok(vec![self.scalar(expr)?])
    }

    fn scalar(&self, expr: &Expr) -> Result<f64, FormulaError> {
        Ok(match expr {
            Expr::Number(value) => *value,
            Expr::Cell(reference) => self.value(self.cell(*reference)?).unwrap_or(0.0),
            Expr::Range(..) => return error("Rozsah jde použít jen jako argument funkce."),
            Expr::Negate(inner) => -self.scalar(inner)?,
            Expr::Binary(op, left, right) => {
                let (a, b) = (self.scalar(left)?, self.scalar(right)?);
                match op {
                    '+' => a + b,
                    '-' => a - b,
                    '*' => a * b,
                    '/' => a / b,
                    _ => a.powf(b),
                }
            }
            Expr::Call(name, args) => self.call(name, args)?,
        })
    }

    fn call(&self, name: &str, args: &[Expr]) -> Result<f64, FormulaError> {
        let mut values = Vec::new();
        for arg in args {
            values.extend(self.values(arg)?);
        }
        let first = || {
            values
                .first()
                .copied()
                .ok_or_else(|| FormulaError(format!("Funkce „{name}“ potřebuje argument.")))
        };
        Ok(match name {
            "sum" => values.iter().sum(),
            "mean" | "avg" | "average" => {
                if values.is_empty() {
                    0.0
                } else {
                    values.iter().sum::<f64>() / values.len() as f64
                }
            }
            "min" => values.iter().copied().fold(f64::INFINITY, f64::min),
            "max" => values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            "count" => values.len() as f64,
            "abs" => first()?.abs(),
            "floor" => first()?.floor(),
            "ceil" => first()?.ceil(),
            "round" => {
                let digits = values.get(1).copied().unwrap_or(0.0).round();
                let scale = 10f64.powf(digits);
                (first()? * scale).round() / scale
            }
            _ => return error(format!("Neznámá funkce „{name}“.")),
        })
    }
}
