//! A manifest describes controls, never executable handlers. Persist *resolved*
//! effects rather than a reference into an updateable, untrusted package.
use super::{
    Manifest,
    tools::{Step, Tool},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Effect {
    Hide,
    Wrap,
    Underline,
    Monospace,
    Center,
    ReduceMotion,
    TextSize,
    LineHeight,
    Measure,
    LetterSpacing,
}
impl Effect {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Hide => "Hide",
            Self::Wrap => "Wrap",
            Self::Underline => "Underline",
            Self::Monospace => "Monospace",
            Self::Center => "Center",
            Self::ReduceMotion => "Reduce motion",
            Self::TextSize => "Text size",
            Self::LineHeight => "Line height",
            Self::Measure => "Max width",
            Self::LetterSpacing => "Letter spacing",
        }
    }
    // A knob's range, initial position and unit are browser-owned.
    pub(crate) fn scale(self) -> Option<(u16, u16, u16, &'static str)> {
        Some(match self {
            Self::TextSize => (80, 180, 100, "%"),
            Self::LineHeight => (110, 220, 160, "%"),
            Self::Measure => (36, 100, 68, " ch"),
            Self::LetterSpacing => (0, 12, 0, " / 100 em"),
            _ => return None,
        })
    }
    pub(crate) fn accepts(self, n: u16) -> bool {
        self.scale()
            .map_or(n <= 1, |(min, max, _, _)| (min..=max).contains(&n))
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Binding {
    pub(crate) effect: Effect,
    pub(crate) selector: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Control {
    pub(crate) label: String,
    pub(crate) binding: Binding,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Setting {
    pub(crate) binding: Binding,
    pub(crate) value: u16,
}
impl Binding {
    fn valid(&self) -> bool {
        Step::valid_target(&self.selector)
    }
}
impl Setting {
    pub(crate) fn valid(&self) -> bool {
        self.binding.valid() && self.binding.effect.accepts(self.value)
    }
    pub(crate) fn summary(&self) -> String {
        let v = match self.binding.effect.scale() {
            Some((_, _, _, unit)) => format!("{}{unit}", self.value),
            None => if self.value == 0 { "off" } else { "on" }.to_owned(),
        };
        format!(
            "{} · {} · {v}",
            self.binding.effect.label(),
            self.binding.selector
        )
    }
}
impl Control {
    pub(crate) fn initial(&self) -> Setting {
        Setting {
            binding: self.binding.clone(),
            value: self.binding.effect.scale().map_or(0, |(_, _, n, _)| n),
        }
    }
}
impl Manifest {
    pub(super) fn validate_panel(&self) -> Result<(), String> {
        if self.toolbar_action != Some(Tool::Panel) {
            return if self.panel.is_empty() {
                Ok(())
            } else {
                Err("Only panel actions may declare panel controls.".into())
            };
        }
        let mut labels = BTreeSet::new();
        let mut bindings = BTreeSet::new();
        if !(1..=6).contains(&self.panel.len())
            || self.panel.iter().any(|c| {
                !(1..=24).contains(&c.label.len())
                    || c.label.trim() != c.label
                    || !c
                        .label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b" ._-".contains(&b))
                    || !c.binding.valid()
                    || !labels.insert(c.label.to_ascii_lowercase())
                    || !bindings.insert(&c.binding)
            })
        {
            return Err("Declare 1–6 distinct native panel controls with short labels and safe display targets.".into());
        }
        Ok(())
    }
    pub(crate) fn accepts_settings(&self, values: &[Setting]) -> bool {
        self.toolbar_action == Some(Tool::Panel)
            && self.panel.len() == values.len()
            && self
                .panel
                .iter()
                .zip(values)
                .all(|(item, setting)| item.binding == setting.binding && setting.valid())
    }
    pub(super) fn same_panel_scope(&self, old: &Self) -> bool {
        self.panel.len() == old.panel.len()
            && self
                .panel
                .iter()
                .zip(&old.panel)
                .all(|(a, b)| a.binding == b.binding)
    }
}
