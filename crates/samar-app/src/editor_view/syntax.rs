//! Barvy zvýraznění Markdownu a přenos zvýraznění do sazby (atributy řádků cosmic-textu).

use iced::Color;
use iced::advanced::graphics::text::cosmic_text::{
    Attrs, AttrsList, Buffer, Color as TextColor, Style as FontStyle, Weight,
};
use samar_md::{Class, Highlighter, Segment};

use super::state::FamilySpec;

/// Barva každého druhu textu; obyčejný text má barvu widgetu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyntaxColors {
    pub marker: Color,
    pub heading: Color,
    pub quote: Color,
    pub code: Color,
    pub link: Color,
    pub tag: Color,
    pub highlight: Color,
    pub comment: Color,
    pub strike: Color,
    pub frontmatter: Color,
}

impl SyntaxColors {
    fn color(&self, class: Class) -> Option<Color> {
        Some(match class {
            Class::Text => return None,
            Class::Marker => self.marker,
            Class::Heading => self.heading,
            Class::Quote => self.quote,
            Class::Code => self.code,
            Class::Link => self.link,
            Class::Tag => self.tag,
            Class::Highlight => self.highlight,
            Class::Comment => self.comment,
            Class::Strike => self.strike,
            Class::Frontmatter => self.frontmatter,
        })
    }
}

fn text_color(color: Color) -> TextColor {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    TextColor::rgba(
        channel(color.r),
        channel(color.g),
        channel(color.b),
        channel(color.a),
    )
}

/// Atributy řádku se zvýrazněnými úseky (bajtové rozsahy v řádku).
pub(super) fn attrs_list(
    family: FamilySpec,
    segments: &[Segment],
    colors: &SyntaxColors,
) -> AttrsList {
    let base = family.attrs();
    let mut list = AttrsList::new(&base);
    for segment in segments {
        let mut attrs: Attrs<'static> = family.attrs();
        if let Some(color) = colors.color(segment.style.class) {
            attrs = attrs.color(text_color(color));
        }
        if segment.style.bold {
            attrs = attrs.weight(Weight::BOLD);
        }
        if segment.style.italic {
            attrs = attrs.style(FontStyle::Italic);
        }
        list.add_span(segment.range.clone(), &attrs);
    }
    list
}

/// Přepočítá zvýraznění řádků od `from` (nejméně `count`, pak dokud se mění stav) a uloží ho
/// do sazby. Bez barev se nic neděje.
pub(super) fn rehighlight(
    buffer: &mut Buffer,
    highlighter: &mut Highlighter,
    colors: Option<&SyntaxColors>,
    family: FamilySpec,
    from: usize,
    count: usize,
) {
    let Some(colors) = colors else {
        return;
    };
    if highlighter.len() != buffer.lines.len() {
        highlighter.reset(buffer.lines.len());
        return rehighlight(buffer, highlighter, Some(colors), family, 0, usize::MAX);
    }
    let mut results = Vec::new();
    {
        let lines = &buffer.lines;
        highlighter.update(
            from,
            count,
            |index| lines[index].text().to_owned(),
            |index, segments| results.push((index, segments)),
        );
    }
    for (index, segments) in results {
        buffer.lines[index].set_attrs_list(attrs_list(family, &segments, colors));
    }
}
