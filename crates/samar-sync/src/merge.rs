//! 3-way slučování textu po řádcích (jako `diff3`): ze základu a dvou úprav vznikne text se
//! oběma změnami, pokud se úpravy nepotkaly na stejných řádcích.

/// Největší velikost tabulky shod (řádky × řádky); větší soubory se nesloučují.
const MAX_CELLS: usize = 25_000_000;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Hunk {
    /// Řádky základu `[start, end)`, které se nahrazují.
    start: usize,
    end: usize,
    lines: Vec<String>,
}

fn split(text: &str) -> Vec<String> {
    text.split_inclusive('\n').map(str::to_owned).collect()
}

/// Rozdíly mezi `base` a `other` jako nahrazení úseků základu (LCS).
fn hunks(base: &[String], other: &[String]) -> Option<Vec<Hunk>> {
    let (n, m) = (base.len(), other.len());
    if n.checked_mul(m)? > MAX_CELLS {
        return None;
    }
    // table[i][j] = délka nejdelší společné posloupnosti base[i..] a other[j..].
    let width = m + 1;
    let mut table = vec![0u32; (n + 1) * width];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            table[i * width + j] = if base[i] == other[j] {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let mut result = Vec::new();
    let (mut i, mut j) = (0, 0);
    let mut open: Option<(usize, usize)> = None; // (začátek v base, začátek v other)
    let close = |open: &mut Option<(usize, usize)>, i: usize, j: usize, result: &mut Vec<Hunk>| {
        if let Some((bs, os)) = open.take() {
            result.push(Hunk {
                start: bs,
                end: i,
                lines: other[os..j].to_vec(),
            });
        }
    };
    while i < n || j < m {
        if i < n && j < m && base[i] == other[j] {
            close(&mut open, i, j, &mut result);
            i += 1;
            j += 1;
        } else {
            if open.is_none() {
                open = Some((i, j));
            }
            if j < m && (i == n || table[i * width + j + 1] >= table[(i + 1) * width + j]) {
                j += 1;
            } else {
                i += 1;
            }
        }
    }
    close(&mut open, i, j, &mut result);
    Some(result)
}

/// Sloučí `ours` a `theirs` nad společným `base`. Vrací `None`, když se úpravy střetly
/// (nebo je soubor příliš velký); jinak sloučený text.
pub fn merge3(base: &str, ours: &str, theirs: &str) -> Option<String> {
    if ours == theirs {
        return Some(ours.to_owned());
    }
    if ours == base {
        return Some(theirs.to_owned());
    }
    if theirs == base {
        return Some(ours.to_owned());
    }
    let base_lines = split(base);
    let a = hunks(&base_lines, &split(ours))?;
    let b = hunks(&base_lines, &split(theirs))?;
    let mut out = String::new();
    let (mut ia, mut ib) = (0, 0);
    let mut pos = 0;
    let copy = |out: &mut String, from: usize, to: usize| {
        for line in &base_lines[from..to] {
            out.push_str(line);
        }
    };
    while ia < a.len() || ib < b.len() {
        let next = match (a.get(ia), b.get(ib)) {
            (Some(x), Some(y)) => {
                let overlap = x.start < y.end && y.start < x.end
                    || (x.start == y.start && (x.start == x.end || y.start == y.end));
                if overlap {
                    // Stejná úprava na obou stranách se vezme jednou, jinak je to střet.
                    if x == y {
                        copy(&mut out, pos, x.start);
                        out.extend(x.lines.iter().map(String::as_str));
                        pos = x.end;
                        ia += 1;
                        ib += 1;
                        continue;
                    }
                    return None;
                }
                if x.start <= y.start {
                    ia += 1;
                    x
                } else {
                    ib += 1;
                    y
                }
            }
            (Some(x), None) => {
                ia += 1;
                x
            }
            (None, Some(y)) => {
                ib += 1;
                y
            }
            (None, None) => break,
        };
        copy(&mut out, pos, next.start);
        out.extend(next.lines.iter().map(String::as_str));
        pos = next.end;
    }
    copy(&mut out, pos, base_lines.len());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_edits_are_both_kept() {
        let base = "a\nb\nc\nd\ne\n";
        let ours = "a\nB\nc\nd\ne\n";
        let theirs = "a\nb\nc\nd\nE\n";
        assert_eq!(
            merge3(base, ours, theirs).as_deref(),
            Some("a\nB\nc\nd\nE\n")
        );
    }

    #[test]
    fn insertions_and_deletions_in_different_places_merge() {
        let base = "1\n2\n3\n4\n";
        let ours = "0\n1\n2\n3\n4\n"; // vložený řádek na začátek
        let theirs = "1\n2\n4\n"; // smazaná trojka
        assert_eq!(merge3(base, ours, theirs).as_deref(), Some("0\n1\n2\n4\n"));
    }

    #[test]
    fn the_same_edit_on_both_sides_is_taken_once() {
        let base = "a\nb\nc\n";
        let both = "a\nX\nc\n";
        assert_eq!(merge3(base, both, both).as_deref(), Some(both));
        assert_eq!(
            merge3(base, "a\nX\nc\nd\n", "a\nX\nc\n").as_deref(),
            Some("a\nX\nc\nd\n")
        );
    }

    #[test]
    fn edits_of_the_same_line_conflict() {
        let base = "a\nb\nc\n";
        assert_eq!(merge3(base, "a\nOURS\nc\n", "a\nTHEIRS\nc\n"), None);
        // Úprava proti smazání téhož řádku.
        assert_eq!(merge3(base, "a\nOURS\nc\n", "a\nc\n"), None);
        // Dvě různé vložky na stejné místo.
        assert_eq!(merge3(base, "a\nb\nX\nc\n", "a\nb\nY\nc\n"), None);
    }

    #[test]
    fn one_sided_changes_and_missing_final_newlines_work() {
        assert_eq!(merge3("a\n", "a\nb\n", "a\n").as_deref(), Some("a\nb\n"));
        assert_eq!(merge3("a\n", "a\n", "x\n").as_deref(), Some("x\n"));
        assert_eq!(merge3("a\nb", "a\nB", "A\nb").as_deref(), Some("A\nB"));
        assert_eq!(merge3("", "novy\n", "").as_deref(), Some("novy\n"));
    }

    #[test]
    fn huge_inputs_are_refused_instead_of_eating_memory() {
        let big: String = (0..6000).map(|i| format!("{i}\n")).collect();
        let ours = big.replacen("10\n", "x\n", 1);
        let theirs = big.replacen("5000\n", "y\n", 1);
        assert_eq!(merge3(&big, &ours, &theirs), None);
    }
}
