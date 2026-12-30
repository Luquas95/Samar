//! Zobrazení integrací: tab s AI agentem a tab Média (ADR 0038).

use iced::widget::{Id, Space, column, container, row, scrollable, text, text_input};
use iced::{Element, Length};
use samar_integrations::agent::Provider;
use samar_integrations::media::Kind;

use super::integrations::{ExchangeStatus, IntegrationMessage};
use super::modules;
use super::{Message, Samar};
use crate::style;

fn agent_input_id() -> Id {
    Id::new("agent-input")
}

fn media_input_id() -> Id {
    Id::new("media-input")
}

impl Samar {
    /// Panel AI agenta.
    pub(crate) fn agent_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        if !self.module_on(modules::AGENT) {
            return container(self.label("Modul AI agent je vypnutý.", colors.muted))
                .padding(12)
                .into();
        }
        let state = &self.integ.agent;
        let msg = |m: IntegrationMessage| Message::Integration(m);
        let mut providers = row![self.label("Agent:", colors.muted)]
            .spacing(10)
            .align_y(iced::Alignment::Center);
        for provider in Provider::ALL {
            providers = providers.push(self.small_link(
                provider.label(),
                state.provider == provider,
                msg(IntegrationMessage::AgentProvider(provider)),
            ));
        }
        let context = match &state.context {
            Some(context) => match &context.selection {
                Some(selection) => format!(
                    "Kontext: {} (výběr {}; odpověď ho může nahradit)",
                    context.note,
                    super::bars::plural(selection.chars().count(), "znak", "znaky", "znaků")
                ),
                None => format!("Kontext: {}", context.note),
            },
            None => "Pracovní adresář: vault (žádná poznámka není kontext)".to_owned(),
        };
        let header = row![
            self.label("AI agent", colors.accent),
            Space::new().width(Length::Fixed(16.0)),
            providers,
        ]
        .spacing(8)
        .align_y(iced::Alignment::Center);

        let mut transcript = column![].spacing(14);
        if state.exchanges.is_empty() {
            transcript = transcript.push(self.label(
                "Napiš zadání. Agent běží jako program s vaultem jako pracovním adresářem; příkaz jde změnit v Nastavení (globálně).",
                colors.muted,
            ));
        }
        for (index, exchange) in state.exchanges.iter().enumerate() {
            let mut entry =
                column![self.label(format!("Ty: {}", exchange.prompt), colors.muted)].spacing(4);
            let status = match &exchange.status {
                ExchangeStatus::Running => Some(("běží…".to_owned(), colors.accent)),
                ExchangeStatus::Done => None,
                ExchangeStatus::Stopped => Some(("zastaveno".to_owned(), colors.muted)),
                ExchangeStatus::Failed(error) => Some((error.clone(), colors.accent)),
            };
            if !exchange.answer.is_empty() {
                entry = entry.push(
                    text(exchange.answer.clone())
                        .font(self.ui_font.font)
                        .size(self.theme.font.size)
                        .color(style::color(colors.fg)),
                );
            }
            if let Some((label, color)) = status {
                entry = entry.push(self.label(label, color));
            }
            if exchange.status != ExchangeStatus::Running && !exchange.answer.trim().is_empty() {
                let mut actions = row![self.small_link(
                    "Vložit do poznámky",
                    false,
                    msg(IntegrationMessage::AgentInsert(index)),
                )]
                .spacing(14);
                if exchange
                    .context
                    .as_ref()
                    .is_some_and(|c| c.selection.is_some())
                {
                    actions = actions.push(self.small_link(
                        "Nahradit výběr",
                        true,
                        msg(IntegrationMessage::AgentReplace(index)),
                    ));
                }
                entry = entry.push(actions);
            }
            transcript = transcript.push(entry);
        }

        let input = text_input("Zadání pro agenta…", &state.prompt)
            .style(style::input(&self.theme))
            .id(agent_input_id())
            .font(self.ui_font.font)
            .size(self.theme.font.size)
            .padding([4, 8])
            .on_input(move |v| msg(IntegrationMessage::AgentPrompt(v)))
            .on_submit(msg(IntegrationMessage::AgentSend));
        let mut controls = row![input].spacing(10).align_y(iced::Alignment::Center);
        if self.agent_running() {
            controls = controls.push(self.small_link(
                "Zastavit",
                true,
                msg(IntegrationMessage::AgentStop),
            ));
        } else {
            controls =
                controls.push(self.small_link("Odeslat", true, msg(IntegrationMessage::AgentSend)));
        }
        controls =
            controls.push(self.small_link("Vymazat", false, msg(IntegrationMessage::AgentClear)));

        container(
            column![
                header,
                self.label(context, colors.muted),
                scrollable(transcript).height(Length::Fill),
                controls,
            ]
            .spacing(10),
        )
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    /// Tab Média: hledání a import.
    pub(crate) fn media_view(&self) -> Element<'_, Message> {
        let colors = &self.theme.colors;
        if !self.module_on(modules::MEDIA_IMPORT) {
            return container(self.label("Modul Import médií je vypnutý.", colors.muted))
                .padding(12)
                .into();
        }
        let state = &self.integ.media;
        let msg = |m: IntegrationMessage| Message::Integration(m);
        let mut kinds = row![self.label("Druh:", colors.muted)]
            .spacing(10)
            .align_y(iced::Alignment::Center);
        for kind in Kind::ALL {
            kinds = kinds.push(self.small_link(
                kind.label(),
                state.kind == kind,
                msg(IntegrationMessage::MediaKind(kind)),
            ));
        }
        let input = text_input("Název…", &state.query)
            .style(style::input(&self.theme))
            .id(media_input_id())
            .font(self.ui_font.font)
            .size(self.theme.font.size)
            .padding([4, 8])
            .on_input(move |v| msg(IntegrationMessage::MediaQuery(v)))
            .on_submit(msg(IntegrationMessage::MediaSearch));
        let mut list = column![].spacing(10);
        for (index, item) in state.results.iter().enumerate() {
            let mut title = item.title.clone();
            if let Some(year) = item.year {
                title.push_str(&format!(" ({year})"));
            }
            if let Some(creator) = &item.creator {
                title.push_str(&format!(" — {creator}"));
            }
            let mut entry = column![
                row![
                    self.label(title, colors.fg),
                    Space::new().width(Length::Fill),
                    self.small_link(
                        "Importovat",
                        true,
                        msg(IntegrationMessage::MediaImport(index))
                    ),
                ]
                .spacing(10)
            ]
            .spacing(2);
            if !item.genres.is_empty() {
                entry = entry.push(self.label(item.genres.join(", "), colors.muted));
            }
            if !item.summary.is_empty() {
                let short: String = item.summary.chars().take(240).collect();
                entry = entry.push(self.label(short, colors.muted));
            }
            list = list.push(entry);
        }
        container(
            column![
                self.label("Import médií", colors.accent),
                kinds,
                row![
                    input,
                    self.small_link("Hledat", true, msg(IntegrationMessage::MediaSearch)),
                ]
                .spacing(10)
                .align_y(iced::Alignment::Center),
                self.label(state.status.clone().unwrap_or_default(), colors.muted),
                scrollable(list).height(Length::Fill),
            ]
            .spacing(10),
        )
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}
