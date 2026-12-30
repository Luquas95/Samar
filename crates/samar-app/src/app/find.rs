//! Hledat a nahradit v otevřené poznámce (Ctrl+F, Ctrl+H): lišta nad editorem, zvýraznění
//! shod v textu, přeskakování mezi shodami a nahrazení jedné i všech (včetně regulárních výrazů).

use std::ops::Range;

use iced::Task;
use iced::widget::{Id, operation};
use samar_core::fold_text;
use samar_editor::{Search, SearchOptions};

use super::{Message, Samar};

pub(crate) fn input_id() -> Id {
    Id::new("find-input")
}

/// Přepínače voleb hledání.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Toggle {
    Regex,
    CaseSensitive,
    WholeWord,
    /// Hledat jen ve výběru, který byl při otevření lišty (#213).
    InSelection,
}

/// Stav lišty hledání.
#[derive(Debug, Default)]
pub(crate) struct Find {
    pub(crate) query: String,
    pub(crate) replacement: String,
    pub(crate) options: SearchOptions,
    /// Ukázat i pole pro nahrazení (Ctrl+H).
    pub(crate) replace_visible: bool,
    matches: Vec<Range<usize>>,
    current: Option<usize>,
    /// Chyba v regulárním výrazu.
    pub(crate) error: Option<String>,
    /// Hledá se jako ve fulltextu, bez ohledu na diakritiku: dotaz přišel z hledání ve vaultu.
    folded: bool,
    /// Pro kterou verzi textu a poznámku jsou shody spočítané.
    stamp: Option<(u64, bool, Option<String>)>,
    /// Výběr v editoru při otevření lišty (znaky); nabízí se pro „Ve výběru“.
    selection: Option<Range<usize>>,
    /// Hledá se jen v tomto úseku („Ve výběru“).
    pub(crate) scope: Option<Range<usize>>,
}

impl Find {
    pub(crate) fn count(&self) -> usize {
        self.matches.len()
    }

    /// Pořadí aktuální shody od jedné, je-li nějaká.
    pub(crate) fn position(&self) -> Option<usize> {
        self.current.map(|index| index + 1)
    }

    /// Dopočítá shody v `text`; aktuální je první od pozice `from` (dokola).
    fn recompute(&mut self, text: &str, from: usize) {
        self.error = None;
        // Převod zachová počet znaků, pozice shod proto platí i v původním textu.
        let fold = self.folds();
        let (query, folded) = if fold {
            (fold_text(&self.query), Some(fold_text(text)))
        } else {
            (self.query.clone(), None)
        };
        let text = folded.as_deref().unwrap_or(text);
        let search = match Search::new(&query, self.options) {
            Ok(search) => search,
            Err(error) => {
                self.error = Some(error.to_string());
                None
            }
        };
        self.matches = search.map(|s| s.find_all(text)).unwrap_or_default();
        if let Some(scope) = &self.scope {
            self.matches
                .retain(|range| range.start >= scope.start && range.end <= scope.end);
        }
        self.current = self
            .matches
            .iter()
            .position(|range| range.start >= from)
            .or(if self.matches.is_empty() {
                None
            } else {
                Some(0)
            });
    }

    /// Hledá se bez ohledu na diakritiku? Regulární výraz a rozlišení velikosti písmen chtějí
    /// text přesně.
    fn folds(&self) -> bool {
        self.folded && !self.options.regex && !self.options.case_sensitive
    }

    /// Nahradí v `text` všechny shody nezávislé na diakritice. Vrací nahrazovaný úsek (znaky)
    /// a jeho nový text.
    fn replace_folded(&self, text: &str) -> Option<(Range<usize>, String)> {
        let span = self.matches.first()?.start..self.matches.last()?.end;
        let chars: Vec<char> = text.chars().collect();
        let mut out = String::new();
        let mut at = span.start;
        for range in &self.matches {
            out.extend(chars.get(at..range.start)?);
            out.push_str(&self.replacement);
            at = range.end;
        }
        Some((span, out))
    }

    fn search(&self) -> Option<Search> {
        Search::new(&self.query, self.options).ok().flatten()
    }
}

impl Samar {
    /// Otevře lištu (nebo ji jen přeostří); `replace` ukáže i pole pro nahrazení.
    pub(super) fn open_find(&mut self, replace: bool) -> Task<Message> {
        if self.workspace.as_ref().is_none_or(|ws| ws.note().is_none()) {
            return Task::none();
        }
        let selected = self
            .editor
            .selected_text()
            .filter(|text| !text.is_empty() && !text.contains('\n'));
        let mut find = self.find.take().unwrap_or_default();
        let selection = self.editor.editor().selection();
        let range = selection.start()..selection.end();
        if let Some(text) = selected {
            find.query = text;
        } else if !range.is_empty() {
            // Víceřádkový výběr se nabídne jako rozsah hledání.
            find.selection = Some(range);
        }
        find.replace_visible |= replace;
        self.find = Some(find);
        self.refresh_find(true);
        self.editor.set_suspended(true);
        self.tree_focus = false;
        self.panel_cursor = None;
        operation::focus(input_id())
    }

    /// Po otevření výsledku fulltextu (UX-21): otevře lištu hledání s dotazem, vybere první
    /// shodu a odroluje k ní. F3 a Shift+F3 pak skáčou na další a předchozí shodu, klávesnice
    /// zůstává v editoru. Dotaz se zbaví syntaxe fulltextu (uvozovky, `*`, `AND`…); když celý
    /// v textu není, hledá se jeho nejdelší slovo.
    pub(super) fn find_fulltext_match(&mut self, query: &str) {
        self.find_fulltext_match_from(query, 0);
    }

    /// Jako [`Self::find_fulltext_match`], ale vybere první shodu od místa `from` (bajty).
    pub(super) fn find_fulltext_match_from(&mut self, query: &str, from: usize) {
        if self.workspace.is_none() || self.text_hidden() {
            return;
        }
        let text = self.editor.editor().text();
        let Some(query) = find_query(query, &text) else {
            return;
        };
        let mut find = self.find.take().unwrap_or_default();
        find.query = query;
        find.folded = true;
        find.scope = None;
        find.selection = None;
        self.find = Some(find);
        self.refresh_find_from(from);
        self.select_current_match();
        self.publish_highlights();
        self.editor.request_focus();
    }

    /// Zavře lištu; kurzor skončí za aktuální shodou bez výběru, takže nevyskočí lišta nad
    /// výběrem (UX-12). Psaní dotazu výběr nemění.
    pub(super) fn close_find(&mut self) {
        if self.find.is_some() {
            let end = self
                .find
                .as_ref()
                .and_then(|find| find.current.map(|i| find.matches[i].end));
            if let Some(end) = end {
                self.editor.select_range(end..end);
            }
            self.find = None;
            self.editor.set_highlights(Vec::new(), None);
        }
        self.editor.request_focus();
    }

    /// Psaní dotazu shodu jen zvýrazní a odroluje k ní; výběr v editoru zůstane (#213).
    pub(super) fn find_input(&mut self, query: String) {
        if let Some(find) = &mut self.find {
            find.query = query;
        }
        self.refresh_find(true);
        self.reveal_current_match();
    }

    pub(super) fn toggle_find(&mut self, toggle: Toggle) {
        if let Some(find) = &mut self.find {
            match toggle {
                Toggle::Regex => find.options.regex = !find.options.regex,
                Toggle::CaseSensitive => find.options.case_sensitive = !find.options.case_sensitive,
                Toggle::WholeWord => find.options.whole_word = !find.options.whole_word,
                Toggle::InSelection => {
                    find.scope = match find.scope {
                        Some(_) => None,
                        None => find.selection.clone(),
                    };
                }
            }
        }
        self.refresh_find(true);
        self.reveal_current_match();
    }

    /// Přeskočí na další (`delta` 1) nebo předchozí (-1) shodu, dokola.
    pub(super) fn step_find(&mut self, delta: isize) {
        let Some(find) = &mut self.find else {
            return;
        };
        let count = isize::try_from(find.matches.len()).unwrap_or(0);
        if count == 0 {
            return;
        }
        let current = find.current.and_then(|i| isize::try_from(i).ok());
        let next = match (current, delta) {
            (Some(i), delta) => (i + delta).rem_euclid(count),
            (None, d) if d < 0 => count - 1,
            (None, _) => 0,
        };
        find.current = usize::try_from(next).ok();
        self.select_current_match();
        self.publish_highlights();
    }

    /// V režimu čtení se text nemění; nahrazení to řekne, místo aby tiše nic neudělalo.
    fn refuse_replace_in_reading(&mut self) -> bool {
        let reading = self.editor.mode() == samar_core::EditorMode::Reading;
        if reading {
            self.notice =
                Some("V režimu čtení nejde nahrazovat, přepni do úprav (Ctrl+Shift+E).".into());
        }
        reading
    }

    /// Posune rozsah „Ve výběru“ po úpravě, která změnila délku textu o `delta`.
    fn shift_scope(&mut self, delta: isize) {
        if let Some(scope) = self.find.as_mut().and_then(|find| find.scope.as_mut()) {
            scope.end = usize::try_from(scope.end as isize + delta).unwrap_or(scope.start);
        }
    }

    /// Nahradí aktuální shodu a přeskočí na další.
    pub(super) fn replace_current(&mut self) {
        if self.refuse_replace_in_reading() {
            return;
        }
        let Some(find) = &self.find else {
            return;
        };
        let (Some(index), Some(search)) = (find.current, find.search()) else {
            return;
        };
        let range = find.matches[index].clone();
        let text = self.editor.editor().text();
        let replacement = search.replacement(&text, range.clone(), &find.replacement);
        let resume = range.start + replacement.chars().count();
        let delta = replacement.chars().count() as isize - range.len() as isize;
        self.editor.replace_range(range, &replacement);
        self.shift_scope(delta);
        self.touched_by_find();
        self.refresh_find_from(resume);
        self.select_current_match();
    }

    pub(super) fn replace_all_matches(&mut self) {
        if self.refuse_replace_in_reading() {
            return;
        }
        let folded = self.find.as_ref().filter(|find| find.folds()).map(|find| {
            let text = self.editor.editor().text();
            (find.replace_folded(&text), find.count())
        });
        if let Some((replaced, count)) = folded {
            if let Some((span, new)) = replaced {
                let delta = new.chars().count() as isize - span.len() as isize;
                self.editor.replace_range(span, &new);
                self.shift_scope(delta);
                self.touched_by_find();
                self.refresh_find(true);
                self.inform(format!("Nahrazeno: {count}."));
            }
            return;
        }
        let Some(search) = self.find.as_ref().and_then(Find::search) else {
            return;
        };
        let template = self
            .find
            .as_ref()
            .map(|find| find.replacement.clone())
            .unwrap_or_default();
        let scope = self.find.as_ref().and_then(|find| find.scope.clone());
        let count = match scope {
            // Jen ve výběru: úsek se nahradí jednou úpravou (jedno undo).
            Some(scope) => {
                let part: String = self
                    .editor
                    .editor()
                    .text()
                    .chars()
                    .skip(scope.start)
                    .take(scope.len())
                    .collect();
                let (new, count) = search.replace_all(&part, &template);
                if count > 0 {
                    let delta = new.chars().count() as isize - part.chars().count() as isize;
                    self.editor.replace_range(scope, &new);
                    self.shift_scope(delta);
                }
                count
            }
            None => self.editor.replace_all(&search, &template),
        };
        self.touched_by_find();
        self.refresh_find(true);
        if count > 0 {
            self.inform(format!("Nahrazeno: {count}."));
        }
    }

    pub(super) fn set_replacement(&mut self, text: String) {
        if let Some(find) = &mut self.find {
            find.replacement = text;
        }
    }

    /// Úprava z hledání se ukládá jako každá jiná.
    fn touched_by_find(&mut self) {
        if self.workspace.as_ref().is_some_and(|ws| ws.can_autosave()) {
            self.autosave.touch(std::time::Instant::now());
        }
    }

    /// Po změně textu, poznámky nebo panelu přepočítá shody.
    pub(super) fn sync_find(&mut self) {
        let stamp = self.find_stamp();
        let stale = self
            .find
            .as_ref()
            .is_some_and(|find| find.stamp.as_ref() != Some(&stamp));
        if !stale {
            return;
        }
        // Při přepnutí panelu zmizí zvýraznění z editoru, který už není aktivní.
        if let Some(parked) = self
            .workspace
            .as_mut()
            .and_then(crate::workspace::Workspace::parked_editor_mut)
        {
            parked.set_highlights(Vec::new(), None);
        }
        let from = self.editor.editor().selection().start();
        self.refresh_find_from(from);
    }

    fn find_stamp(&self) -> (u64, bool, Option<String>) {
        let workspace = self.workspace.as_ref();
        (
            self.editor.editor().revision(),
            workspace.is_some_and(crate::workspace::Workspace::active_second),
            workspace
                .and_then(|ws| ws.note())
                .map(|note| note.relative().to_owned()),
        )
    }

    fn refresh_find(&mut self, from_selection: bool) {
        let from = if from_selection {
            self.editor.editor().selection().start()
        } else {
            0
        };
        self.refresh_find_from(from);
    }

    fn refresh_find_from(&mut self, from: usize) {
        let stamp = self.find_stamp();
        let text = self.editor.editor().text();
        if let Some(find) = &mut self.find {
            find.recompute(&text, from);
            find.stamp = Some(stamp);
        }
        self.publish_highlights();
    }

    fn publish_highlights(&mut self) {
        let (ranges, current) = self
            .find
            .as_ref()
            .map(|find| (find.matches.clone(), find.current))
            .unwrap_or_default();
        self.editor.set_highlights(ranges, current);
    }

    fn reveal_current_match(&mut self) {
        let start = self
            .find
            .as_ref()
            .and_then(|find| find.current.map(|i| find.matches[i].start));
        if let Some(start) = start {
            self.editor.reveal(start);
        }
    }

    fn select_current_match(&mut self) {
        let range = self
            .find
            .as_ref()
            .and_then(|find| find.current.map(|i| find.matches[i].clone()));
        if let Some(range) = range {
            self.editor.select_range(range);
        }
    }
}

impl Samar {
    /// Lišta hledání nad editorem; `None`, když je zavřená.
    pub(crate) fn find_bar(&self) -> Option<iced::Element<'_, Message>> {
        use iced::widget::{Space, button, column, container, row, text, text_input};
        use iced::{Alignment, Length};

        // Nástěnka a pohledy nemají text, ve kterém by se hledalo.
        if self.text_hidden() {
            return None;
        }
        let find = self.find.as_ref()?;
        let colors = &self.theme.colors;
        let size = self.theme.font.size;
        let font = self.ui_font.font;

        // Přepínače a tlačítka mají tooltip; zapnutý přepínač je podbarvený (UX-22).
        let toggle = |label: &'static str, on: bool, toggle: Toggle, tip: &str| {
            let theme = self.theme.clone();
            let state = if on { "zapnuto" } else { "vypnuto" };
            self.with_tip(
                button(text(label).font(font).size(size))
                    .padding([2, 6])
                    .on_press(Message::ToggleFind(toggle))
                    .style(move |_, status| {
                        let mut style = crate::style::flat_button(&theme, on, status);
                        if on {
                            style.background =
                                Some(crate::style::color(theme.colors.selection).into());
                        }
                        style
                    }),
                format!("{tip} ({state})"),
            )
        };
        let shortcut = |action: &str| {
            self.keymap
                .shortcut(action)
                .map(|shortcut| format!(" ({shortcut})"))
                .unwrap_or_default()
        };
        let action = |label: &str, message: Message, tip: String| {
            let theme = self.theme.clone();
            self.with_tip(
                button(text(label.to_owned()).font(font).size(size))
                    .padding([2, 6])
                    .on_press(message)
                    .style(move |_, status| crate::style::flat_button(&theme, false, status)),
                tip,
            )
        };

        let status = match (&find.error, find.position()) {
            (Some(error), _) => text(error.clone())
                .font(font)
                .size(size)
                .color(crate::style::color(colors.error)),
            (None, Some(position)) => text(format!("{position}/{}", find.count()))
                .font(font)
                .size(size)
                .color(crate::style::color(colors.muted)),
            (None, None) if find.query.is_empty() => text("").font(font).size(size),
            (None, None) => text("0/0")
                .font(font)
                .size(size)
                .color(crate::style::color(colors.muted)),
        };
        let mut bar = column![
            row![
                text_input("Hledat…", &find.query)
                    .style(crate::style::input(&self.theme))
                    .id(input_id())
                    .font(font)
                    .size(size)
                    .on_input(Message::FindInput)
                    .on_submit(Message::FindNext),
                status,
                toggle(
                    "Aa",
                    find.options.case_sensitive,
                    Toggle::CaseSensitive,
                    "Rozlišovat velikost písmen"
                ),
                toggle(
                    "ab",
                    find.options.whole_word,
                    Toggle::WholeWord,
                    "Jen celá slova"
                ),
                toggle(".*", find.options.regex, Toggle::Regex, "Regulární výraz"),
                if find.selection.is_some() {
                    toggle(
                        "Ve výběru",
                        find.scope.is_some(),
                        Toggle::InSelection,
                        "Hledat jen ve vybraném textu",
                    )
                } else {
                    iced::Element::from(Space::new())
                },
                action(
                    "▲",
                    Message::FindPrevious,
                    format!("Předchozí shoda{}", shortcut("find-previous"))
                ),
                action(
                    "▼",
                    Message::FindNext,
                    format!("Další shoda{}", shortcut("find-next"))
                ),
                action("×", Message::CloseFind, "Zavřít hledání (Esc)".to_owned()),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(4);
        if find.replace_visible {
            bar = bar.push(
                row![
                    text_input("Nahradit čím…", &find.replacement)
                        .style(crate::style::input(&self.theme))
                        .font(font)
                        .size(size)
                        .on_input(Message::ReplacementInput)
                        .on_submit(Message::ReplaceOne),
                    action(
                        "Nahradit",
                        Message::ReplaceOne,
                        "Nahradit aktuální shodu (Enter v poli)".to_owned()
                    ),
                    action(
                        "Nahradit vše",
                        Message::ReplaceAll,
                        "Nahradit všechny shody".to_owned()
                    ),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
        Some(container(bar).padding([6, 12]).width(Length::Fill).into())
    }
}

/// Text pro hledání v poznámce z dotazu fulltextu: bez syntaxe FTS. Celý dotaz, když je
/// v `text`, jinak jeho nejdelší slovo, které v textu je. Velikost písmen ani diakritika
/// nerozhodují, stejně jako v indexu.
pub(super) fn find_query(query: &str, text: &str) -> Option<String> {
    let words: Vec<&str> = query
        .split(|c: char| c.is_whitespace() || matches!(c, '"' | '*' | '(' | ')' | '^'))
        .filter(|word| !word.is_empty() && !matches!(*word, "AND" | "OR" | "NOT" | "NEAR"))
        .collect();
    let folded = fold_text(text);
    let phrase = words.join(" ");
    if !phrase.is_empty() && folded.contains(&fold_text(&phrase)) {
        return Some(phrase);
    }
    let mut candidates = words;
    candidates.sort_by_key(|word| std::cmp::Reverse(word.chars().count()));
    candidates
        .into_iter()
        .find(|word| folded.contains(&fold_text(word)))
        .map(str::to_owned)
}
