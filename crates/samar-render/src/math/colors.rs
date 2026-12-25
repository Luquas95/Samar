//! Barvy balíčku `xcolor`, které RaTeX nezná a beze slova by je vynechal.

use ratex_types::color::Color;

/// Základní jména a paleta `dvipsnames`; jména, která RaTeX zná (i s jinou velikostí písmen),
/// tu nejsou.
const NAMES: [(&str, &str); 57] = [
    ("Apricot", "FBB982"),
    ("Aquamarine", "00B5BE"),
    ("Bittersweet", "C04F17"),
    ("BlueGreen", "00B3B8"),
    ("BlueViolet", "473992"),
    ("BrickRed", "B6321C"),
    ("BurntOrange", "F7921D"),
    ("CadetBlue", "74729A"),
    ("CarnationPink", "F282B4"),
    ("Cerulean", "00A2E3"),
    ("CornflowerBlue", "41B0E4"),
    ("Dandelion", "FDBC42"),
    ("DarkOrchid", "A4538A"),
    ("Emerald", "00A99D"),
    ("ForestGreen", "009B55"),
    ("Goldenrod", "FFDF42"),
    ("GreenYellow", "DFE674"),
    ("JungleGreen", "00A99A"),
    ("Lavender", "F49EC4"),
    ("LimeGreen", "8DC73E"),
    ("Mahogany", "A9341F"),
    ("Melon", "F89E7B"),
    ("MidnightBlue", "006795"),
    ("Mulberry", "A93C93"),
    ("NavyBlue", "006EB8"),
    ("OliveGreen", "3C8031"),
    ("OrangeRed", "ED135A"),
    ("Orchid", "AF72B0"),
    ("Peach", "F7965A"),
    ("Periwinkle", "7977B8"),
    ("PineGreen", "008B72"),
    ("Plum", "92268F"),
    ("ProcessBlue", "00B0F0"),
    ("RawSienna", "974006"),
    ("RedOrange", "F26035"),
    ("RedViolet", "A1246B"),
    ("Rhodamine", "EF559F"),
    ("RoyalBlue", "0071BC"),
    ("RoyalPurple", "613F99"),
    ("RubineRed", "ED017D"),
    ("Salmon", "F69289"),
    ("SeaGreen", "3FBC9D"),
    ("Sepia", "671800"),
    ("SkyBlue", "46C5DD"),
    ("SpringGreen", "C6DC67"),
    ("Tan", "DA9D76"),
    ("TealBlue", "00AEB3"),
    ("Thistle", "D883B7"),
    ("Turquoise", "00B4CE"),
    ("Violet", "58429B"),
    ("VioletRed", "EF58A0"),
    ("WildStrawberry", "EE2967"),
    ("YellowGreen", "98CC70"),
    ("YellowOrange", "FAA21A"),
    ("darkgray", "404040"),
    ("lightgray", "BFBFBF"),
    ("violet", "800080"),
];

/// Barva jako `rrggbb`; `None`, když ji RaTeX zná sám, nebo když ji nezná ani Samar. Bez `#`,
/// které by v těle `\newcommand` znamenalo argument.
pub(super) fn hex(model: Option<&str>, value: &str) -> Option<String> {
    match model.map(str::trim).filter(|model| !model.is_empty()) {
        Some(model) => {
            let color = Color::from_model(model, value)?;
            let [r, g, b] = [color.r, color.g, color.b]
                .map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8);
            Some(format!("{r:02x}{g:02x}{b:02x}"))
        }
        None => NAMES
            .iter()
            .find(|(name, _)| *name == value)
            .map(|(_, hex)| (*hex).to_owned()),
    }
}
