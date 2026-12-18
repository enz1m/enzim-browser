//! Presentation only. No origin, access decision, system or theme override.
use super::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Layout {
    #[default]
    Essential,
    Studio,
    Compact,
    Tiles,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Accent {
    #[default]
    System,
    Berry,
    Mint,
    Royal,
    Teal,
    Sky,
    Cyan,
    Indigo,
    Violet,
    Marine,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Appearance {
    pub(crate) layout: Layout,
    #[serde(default)]
    pub(crate) accent: Accent,
}

impl Appearance {
    pub(crate) fn review(self) -> String {
        format!(
            "Native popup · {:?} / {:?} · follows browser theme",
            self.layout, self.accent
        )
    }

    // Preserve high contrast and unknown themes when applying a package accent.
    pub(crate) fn theme(self, host: &iced::Theme) -> Option<iced::Theme> {
        let mut t = enzui_theme::EnzTheme::from_iced(host)?;
        let p = &t.palette;
        if p.text_muted == p.text || p.surface == p.background && p.surface == p.surface_alt {
            return None;
        }
        let (day, night): (u32, u32) = match self.accent {
            Accent::System => return None,
            Accent::Berry => (0xb23144, 0xff999a),
            Accent::Mint => (0x087265, 0x66e5bd),
            Accent::Royal => (0x305abe, 0x99c8ff),
            Accent::Teal => (0x007061, 0x79e0b7),
            Accent::Sky => (0x096589, 0x86ddff),
            Accent::Cyan => (0x096489, 0x72dbe9),
            Accent::Indigo => (0x384fb2, 0xa8bcff),
            Accent::Violet => (0x5c45b4, 0xc6baff),
            Accent::Marine => (0x13649f, 0x7addff),
        };
        let rgb = if p.is_dark() { night } else { day };
        t.palette = t.palette.with_accent(iced::Color::from_rgb8(
            (rgb >> 16) as u8,
            (rgb >> 8) as u8,
            rgb as u8,
        ));
        Some(t.iced_theme())
    }
}
