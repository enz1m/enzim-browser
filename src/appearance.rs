//! The browser's own look: what the Appearance popup edits, kept in the
//! application's theme file (`<config>/enzui/dev.enzim.Browser.toml`).
//!
//! Every setting is a token of the shared theme schema, so the file stays one
//! any enzUI theme editor reads, and the tokens it does not set keep coming
//! from the desktop's theme. The browser's chrome has sizes of its own; a
//! sizing token changes one only when a theme file sets it.

use enzui_core::theme_file::registry::{self, TokenValue};
use enzui_core::theme_file::{ModePreference, ThemeDocument};
use enzui_theme::{EnzTheme, EnzThemeMode, MaterialStyle, WindowFrame};
use iced::Color;
use std::path::Path;

/// What the window frame is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Frame {
    /// The theme's background colour.
    Solid,
    /// The background colour under the theme's grain.
    Grain,
    /// A see-through fill the compositor blurs what is behind.
    Glass(Glass),
}
impl Frame {
    fn resolve(frame: WindowFrame, intensity: f32) -> Self {
        match frame {
            WindowFrame::Glass(style) => Self::Glass(Glass::of(style)),
            WindowFrame::Opaque => Self::Solid,
            WindowFrame::App if intensity == 0.0 => Self::Solid,
            WindowFrame::App => Self::Grain,
        }
    }
}

/// How much of what is behind a glass frame shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Glass {
    Clear,
    Regular,
    Frosted,
}
impl Glass {
    pub(crate) const ALL: [Self; 3] = [Self::Clear, Self::Regular, Self::Frosted];
    fn token(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Regular => "glass",
            Self::Frosted => "frosted",
        }
    }
    /// How opaque the frame's own colour is over what the compositor shows.
    pub(crate) fn tint(self) -> f32 {
        match self {
            Self::Clear => 0.5,
            Self::Regular => 0.68,
            Self::Frosted => 0.84,
        }
    }
    /// How bright the light along the frame's edge is, 0 to 1: clearer glass
    /// has the sharper edge.
    pub(crate) fn edge(self) -> f32 {
        match self {
            Self::Clear => 0.75,
            Self::Regular => 0.6,
            Self::Frosted => 0.45,
        }
    }
    /// How bright the sheen across the frame is, 0 to 1.
    pub(crate) fn shine(self) -> f32 {
        match self {
            Self::Clear => 0.55,
            Self::Regular => 0.45,
            Self::Frosted => 0.3,
        }
    }
    /// The framework's material of this level, where the compositor paints it.
    pub(crate) fn material(self) -> MaterialStyle {
        match self {
            Self::Clear => MaterialStyle::Clear,
            Self::Regular => MaterialStyle::Regular,
            Self::Frosted => MaterialStyle::Frosted,
        }
    }
    fn of(style: MaterialStyle) -> Self {
        match style {
            MaterialStyle::Clear | MaterialStyle::Lens => Self::Clear,
            MaterialStyle::Frosted | MaterialStyle::FlatFrosted | MaterialStyle::Solid => {
                Self::Frosted
            }
            _ => Self::Regular,
        }
    }
}

/// A colour theme of the popup: an accent for each mode, and the frame and
/// the surfaces of the chrome tinted a little towards the accent's hue.
pub(crate) struct Scheme {
    pub(crate) name: &'static str,
    light: Color,
    dark: Color,
}
pub(crate) const SCHEMES: [Scheme; 7] = [
    Scheme::new("Blue", (0x2a, 0x6f, 0xdb), (0x5b, 0x9c, 0xf5)),
    Scheme::new("Teal", (0x0d, 0x8a, 0x82), (0x2f, 0xb5, 0xaa)),
    Scheme::new("Green", (0x2b, 0x8a, 0x45), (0x4c, 0xb8, 0x6a)),
    Scheme::new("Amber", (0xb8, 0x72, 0x0a), (0xe3, 0xa0, 0x2c)),
    Scheme::new("Orange", (0xd2, 0x55, 0x1f), (0xee, 0x7d, 0x47)),
    Scheme::new("Rose", (0xcc, 0x37, 0x66), (0xec, 0x6a, 0x90)),
    Scheme::new("Violet", (0x6f, 0x4f, 0xd0), (0x95, 0x7a, 0xf0)),
];
/// How far a neutral moves from grey towards a scheme's hue, as OKLab
/// chroma: enough to tell two schemes apart by their frames, and little
/// enough that text and page content keep their contrast. In the light
/// mode it also shrinks towards white, which stays white.
const TINT: f32 = 0.016;
const LIGHT_TINT_PER_SHADE: f32 = 0.45;

impl Scheme {
    const fn new(name: &'static str, light: (u8, u8, u8), dark: (u8, u8, u8)) -> Self {
        Self {
            name,
            light: Color::from_rgb8(light.0, light.1, light.2),
            dark: Color::from_rgb8(dark.0, dark.1, dark.2),
        }
    }
    pub(crate) fn accent(&self, mode: EnzThemeMode) -> Color {
        match mode {
            EnzThemeMode::Light => self.light,
            EnzThemeMode::Dark => self.dark,
        }
    }
    /// The palette roles this scheme sets for `mode`, as the theme file
    /// keeps them: eight bits a channel.
    fn roles(&self, mode: EnzThemeMode) -> Vec<(&'static str, Color)> {
        let mut theme = match mode {
            EnzThemeMode::Light => EnzTheme::light(),
            EnzThemeMode::Dark => EnzTheme::dark(),
        };
        let accent = self.accent(mode);
        let [_, a, b] = oklab(accent);
        let hue = b.atan2(a);
        let tokens = |role: &str| registry::token(role).expect("a palette role of the schema");
        for role in TINTED_ROLES {
            let token = tokens(role);
            let TokenValue::Color(neutral) = token.read(&theme) else {
                continue;
            };
            let [lightness, ..] = oklab(neutral);
            let chroma = match mode {
                EnzThemeMode::Dark => TINT,
                EnzThemeMode::Light => TINT.min((1.0 - lightness) * LIGHT_TINT_PER_SHADE),
            };
            let tinted = from_oklab([lightness, chroma * hue.cos(), chroma * hue.sin()]);
            token.write(&mut theme, &TokenValue::Color(tinted));
        }
        // After the tint: the soft accent is mixed from the background.
        theme.palette = theme.palette.with_accent(accent);
        TINTED_ROLES
            .into_iter()
            .chain(ACCENT_ROLES)
            .filter_map(|role| match tokens(role).read(&theme) {
                TokenValue::Color(color) => Some((role, eight_bits(color))),
                _ => None,
            })
            .collect()
    }
}

/// Glass's tint for a colour scheme: `accent`'s hue with far more colour
/// than the frame carries, which glass, diluting its tint over the
/// backdrop, would lose. Light glass keeps `base`'s lightness, up to where
/// it stays light glass with dark ink. Dark glass rescales its colour to a
/// dark ceiling, so a tint as dark as `base` would add no hue over a light
/// page: its tint is mid-light, still below where glass turns light.
pub(crate) fn glass_tint(base: Color, accent: Color, dark: bool) -> Color {
    let [lightness, ..] = oklab(base);
    let [_, a, b] = oklab(accent);
    let hue = b.atan2(a);
    let (lightness, chroma) = if dark {
        (0.6, 0.07)
    } else {
        (lightness.min(0.9), 0.07)
    };
    from_oklab([lightness, chroma * hue.cos(), chroma * hue.sin()])
}

fn eight_bits(color: Color) -> Color {
    let [r, g, b, _] = color.into_rgba8();
    Color::from_rgb8(r, g, b)
}
/// `color` as OKLab lightness and its two opponent axes.
fn oklab(color: Color) -> [f32; 3] {
    let linear = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let (r, g, b) = (linear(color.r), linear(color.g), linear(color.b));
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}
fn from_oklab([lightness, a, b]: [f32; 3]) -> Color {
    let l = (lightness + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (lightness - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (lightness - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    let encoded = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.003_130_8 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        }
    };
    Color::from_rgb(
        encoded(4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s),
        encoded(-1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s),
        encoded(-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s),
    )
}

/// Where the chrome's colours come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Colours {
    /// The desktop's theme.
    Desktop,
    /// `SCHEMES[0]`.
    Scheme(usize),
    /// Palette roles written into the file by hand, or by another build:
    /// shown as they are, and replaced only when a scheme is chosen.
    Custom,
}

/// What the popup tunes of a glass frame beside its level. These are the
/// browser's own, not tokens of the theme schema: the file keeps them in a
/// `[browser.glass]` table, which other readers of the file pass over.
/// `None` is the level's own value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct GlassLook {
    pub(crate) tint: Option<f32>,
    pub(crate) edge: Option<f32>,
    pub(crate) shine: Option<f32>,
}
/// A glass frame as it is painted: the level with the popup's own values over it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GlassPaint {
    pub(crate) tint: f32,
    pub(crate) edge: f32,
    pub(crate) shine: f32,
}
pub(crate) const GLASS_TINT: (f32, f32) = (0.2, 0.95);
const GLASS_KEYS: [&str; 3] = ["tint", "edge", "shine"];

impl GlassLook {
    pub(crate) fn over(self, glass: Glass) -> GlassPaint {
        GlassPaint {
            tint: self
                .tint
                .unwrap_or_else(|| glass.tint())
                .clamp(GLASS_TINT.0, GLASS_TINT.1),
            edge: self.edge.unwrap_or_else(|| glass.edge()).clamp(0.0, 1.0),
            shine: self.shine.unwrap_or_else(|| glass.shine()).clamp(0.0, 1.0),
        }
    }
    fn values(self) -> [Option<f32>; 3] {
        [self.tint, self.edge, self.shine]
    }
    /// The values the theme file `text` holds; anything that is not a
    /// number from 0 to 1 is as good as absent.
    pub(crate) fn read(text: &str) -> Self {
        let Ok(file) = text.parse::<toml_edit::DocumentMut>() else {
            return Self::default();
        };
        let value = |key: &str| {
            let number = own_number(&file, "glass", key)?;
            (0.0..=1.0)
                .contains(&number)
                .then(|| (number as f32 * 100.0).round() / 100.0)
        };
        Self {
            tint: value("tint"),
            edge: value("edge"),
            shine: value("shine"),
        }
    }
    /// `text` with the values that differ from the ones it holds set or
    /// taken out; the table goes with its last value. (A `[browser]` header
    /// written by hand and left empty is `save`'s to take out.)
    fn written(self, text: &str) -> String {
        let held = Self::read(text);
        if held == self {
            return text.to_owned();
        }
        let Ok(mut file) = text.parse::<toml_edit::DocumentMut>() else {
            return text.to_owned();
        };
        for ((key, value), was) in GLASS_KEYS.into_iter().zip(self.values()).zip(held.values()) {
            if value != was {
                let value =
                    value.map(|value| f64::from((value.clamp(0.0, 1.0) * 100.0).round()) / 100.0);
                set_own(&mut file, "glass", key, value.map(toml_edit::Value::from));
            }
        }
        file.to_string()
    }
}

/// A number the browser keeps for itself in the theme file, under
/// `[browser.<table>]`.
fn own_number(file: &toml_edit::DocumentMut, table: &str, key: &str) -> Option<f64> {
    let item = file.get("browser")?.get(table)?.get(key)?;
    item.as_float()
        .or_else(|| item.as_integer().map(|whole| whole as f64))
}
/// Sets `[browser.<table>] key`, or takes it out; the table goes with its
/// last value.
fn set_own(
    file: &mut toml_edit::DocumentMut,
    table: &str,
    key: &str,
    value: Option<toml_edit::Value>,
) {
    match value {
        Some(value) => {
            let browser = file.entry("browser").or_insert_with(|| {
                // Emit the nested table without an extra parent table.
                let mut table = toml_edit::Table::new();
                table.set_implicit(true);
                toml_edit::Item::Table(table)
            });
            if let Some(browser) = browser.as_table_like_mut() {
                let own = browser.entry(table).or_insert_with(toml_edit::table);
                if let Some(own) = own.as_table_like_mut() {
                    let _ = own.insert(key, toml_edit::Item::Value(value));
                }
            }
        }
        None => {
            let Some(browser) = file
                .get_mut("browser")
                .and_then(toml_edit::Item::as_table_like_mut)
            else {
                return;
            };
            let emptied = browser
                .get_mut(table)
                .and_then(toml_edit::Item::as_table_like_mut)
                .is_some_and(|own| own.remove(key).is_some() && own.is_empty());
            if emptied {
                let _ = browser.remove(table);
            }
        }
    }
}

/// The address bar's size in the top bar. The browser's own, like the glass
/// values: the file keeps it in a `[browser.address]` table. `None` is the
/// bar as it comes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct AddressBar {
    /// Its height in pixels.
    pub(crate) height: Option<f32>,
    /// How much of the room between the buttons on its two sides it takes,
    /// in percent; the rest is left free beside it, half on each side.
    pub(crate) width: Option<f32>,
}
/// The range of the bar's width, and what it is without a choice. At the
/// top of the range the bar takes all the room it has.
pub(crate) const ADDRESS_WIDTH: (f32, f32, f32) = (40.0, 100.0, 95.0);
/// The range of the bar's height at the baseline text size, and what it is
/// without a choice.
const ADDRESS_HEIGHT: (f32, f32, f32) = (30.0, 50.0, 36.0);
/// The height of the framework's large field at the baseline text size. A
/// bar of that height is the field as it comes; at any other the browser
/// draws the bar's body around a field that fits in it.
const ADDRESS_FIELD: f32 = 40.0;
/// The same in this desktop's pixels.
pub(crate) fn address_field_height() -> f32 {
    enzui_theme::text_scale::ui_px(ADDRESS_FIELD).round()
}
/// The same in this desktop's pixels: the field grows with the desktop's
/// text size, and the range with it.
pub(crate) fn address_height() -> (f32, f32, f32) {
    let ui = |px: f32| enzui_theme::text_scale::ui_px(px).round();
    (
        ui(ADDRESS_HEIGHT.0),
        ui(ADDRESS_HEIGHT.1),
        ui(ADDRESS_HEIGHT.2),
    )
}
fn address_keys() -> [(&'static str, (f32, f32, f32)); 2] {
    [("height", address_height()), ("width", ADDRESS_WIDTH)]
}

impl AddressBar {
    pub(crate) fn height(self) -> f32 {
        self.height.unwrap_or_else(|| address_height().2)
    }
    pub(crate) fn width(self) -> f32 {
        self.width.unwrap_or(ADDRESS_WIDTH.2)
    }
    /// A size as the popup's slider gives it: whole, within its range, and
    /// no choice at all where it is the bar's own.
    fn chosen(value: f32, (low, high, own): (f32, f32, f32)) -> Option<f32> {
        let value = value.clamp(low, high).round();
        (value != own).then_some(value)
    }
    pub(crate) fn with_height(self, height: f32) -> Self {
        Self {
            height: Self::chosen(height, address_height()),
            ..self
        }
    }
    pub(crate) fn with_width(self, width: f32) -> Self {
        Self {
            width: Self::chosen(width, ADDRESS_WIDTH),
            ..self
        }
    }
    fn values(self) -> [Option<f32>; 2] {
        [self.height, self.width]
    }
    /// The sizes the theme file `text` holds; a number outside its range is
    /// as good as absent.
    pub(crate) fn read(text: &str) -> Self {
        let Ok(file) = text.parse::<toml_edit::DocumentMut>() else {
            return Self::default();
        };
        let [height, width] = address_keys().map(|(key, (low, high, _))| {
            let number = own_number(&file, "address", key)? as f32;
            (low..=high).contains(&number).then(|| number.round())
        });
        Self { height, width }
    }
    /// `text` with the sizes that differ from the ones it holds set or
    /// taken out.
    fn written(self, text: &str) -> String {
        let held = Self::read(text);
        if held == self {
            return text.to_owned();
        }
        let Ok(mut file) = text.parse::<toml_edit::DocumentMut>() else {
            return text.to_owned();
        };
        for (((key, _), value), was) in address_keys()
            .into_iter()
            .zip(self.values())
            .zip(held.values())
        {
            if value != was {
                let value = value.map(|value| toml_edit::Value::from(value.round() as i64));
                set_own(&mut file, "address", key, value);
            }
        }
        file.to_string()
    }
}

/// The ranges the popup offers, and the browser's own sizes where no theme
/// file sets one.
pub(crate) const TOOLBAR: (f32, f32, f32) = (50.0, 84.0, 61.0);
pub(crate) const SIDEBAR: (f32, f32, f32) = (180.0, 360.0, 224.0);
pub(crate) const RAIL: (f32, f32, f32) = (44.0, 76.0, 48.0);
pub(crate) const TAB: (f32, f32, f32) = (26.0, 44.0, 32.0);
pub(crate) const RADIUS: (f32, f32) = (0.0, 32.0);
pub(crate) const GRAIN: (f32, f32, f32) = (0.02, 0.10, 0.03);

/// The schema's defaults for the tokens the chrome reads. A resolved theme
/// does not say whether a file set a token, so a value that differs from
/// these is what "a theme set it" means here, and `write` keeps its own
/// values off them.
const SCHEMA_SIZES: [f32; 4] = [48.0, 260.0, 200.0, 34.0];
const SCHEMA_GRAIN: f32 = 0.14;
/// Far enough from a schema default to be told from it, and too little to
/// be seen: sizes are rounded to whole pixels where they are used.
const OFF_DEFAULT: f32 = 0.05;
fn off_default(value: f32, default: f32, by: f32) -> f32 {
    if (value - default).abs() < by {
        default + by
    } else {
        value
    }
}

/// The neutrals a scheme tints: the frame, the surfaces on it and their edges.
const TINTED_ROLES: [&str; 15] = [
    "palette.background",
    "palette.surface",
    "palette.surface_alt",
    "palette.surface_elevated",
    "palette.surface_hover",
    "palette.surface_selected",
    "palette.selected",
    "palette.border",
    "palette.border_strong",
    "palette.field",
    "palette.field_border",
    "palette.field_border_strong",
    "palette.button_primary_bg",
    "palette.button_primary_hover_bg",
    "palette.button_primary_pressed_bg",
];
const ACCENT_ROLES: [&str; 5] = [
    "palette.accent",
    "palette.accent_hover",
    "palette.accent_pressed",
    "palette.accent_soft",
    "palette.focus_ring",
];
const MODES: [EnzThemeMode; 2] = [EnzThemeMode::Light, EnzThemeMode::Dark];

/// The choices of the Appearance popup. `None` leaves a token to the
/// desktop's theme and the browser's defaults.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Appearance {
    /// `None` follows the desktop.
    pub(crate) mode: Option<EnzThemeMode>,
    pub(crate) colours: Colours,
    pub(crate) frame: Frame,
    pub(crate) glass: GlassLook,
    pub(crate) address: AddressBar,
    /// The strength of a grain frame's texture.
    pub(crate) grain: f32,
    pub(crate) radius: Option<f32>,
    pub(crate) toolbar: Option<f32>,
    pub(crate) sidebar: Option<f32>,
    pub(crate) rail: Option<f32>,
    pub(crate) tab: Option<f32>,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            mode: None,
            colours: Colours::Desktop,
            frame: Frame::Grain,
            glass: GlassLook::default(),
            address: AddressBar::default(),
            grain: GRAIN.2,
            radius: None,
            toolbar: None,
            sidebar: None,
            rail: None,
            tab: None,
        }
    }
}

fn number(document: &ThemeDocument, path: &str) -> Option<f32> {
    match document.get(path, EnzThemeMode::Dark) {
        Some(TokenValue::Number(value)) => Some(*value),
        _ => None,
    }
}

impl Appearance {
    /// The choices an application theme document holds.
    pub(crate) fn read(document: &ThemeDocument) -> Self {
        let frame = match document.get("window.frame", EnzThemeMode::Dark) {
            Some(TokenValue::Enum(name)) => WindowFrame::from_name(name).unwrap_or_default(),
            _ => WindowFrame::App,
        };
        let intensity = number(document, "grain.intensity").unwrap_or(GRAIN.2);
        let grain = if intensity > 0.0 { intensity } else { GRAIN.2 };
        Self {
            mode: document
                .declares_mode()
                .then(|| match document.mode_preference() {
                    ModePreference::Light => Some(EnzThemeMode::Light),
                    ModePreference::Dark => Some(EnzThemeMode::Dark),
                    ModePreference::System => None,
                })
                .flatten(),
            colours: Self::colours_of(document),
            frame: Frame::resolve(frame, intensity),
            glass: GlassLook::read(&document.to_toml()),
            address: AddressBar::read(&document.to_toml()),
            grain: ((grain * 100.0).round() / 100.0).clamp(GRAIN.0, GRAIN.1),
            radius: number(document, "window.radius"),
            toolbar: number(document, "sizing.toolbar_height").map(f32::round),
            sidebar: number(document, "sizing.sidebar_width").map(f32::round),
            rail: number(document, "sizing.sidebar_min_width").map(f32::round),
            tab: number(document, "sizing.sidebar_row_height").map(f32::round),
        }
    }

    fn colours_of(document: &ThemeDocument) -> Colours {
        let held = |role: &str, mode| match document.get(role, mode) {
            Some(TokenValue::Color(color)) => Some(eight_bits(*color)),
            _ => None,
        };
        let any = MODES.into_iter().any(|mode| {
            TINTED_ROLES
                .into_iter()
                .chain(ACCENT_ROLES)
                .any(|role| held(role, mode).is_some())
        });
        if !any {
            return Colours::Desktop;
        }
        SCHEMES
            .iter()
            .position(|scheme| {
                MODES.into_iter().all(|mode| {
                    scheme
                        .roles(mode)
                        .into_iter()
                        .all(|(role, color)| held(role, mode) == Some(color))
                })
            })
            .map_or(Colours::Custom, Colours::Scheme)
    }

    /// Writes into `document` the choices that differ from the ones it
    /// holds, leaving every other key of it as it is: what a person wrote
    /// by hand stays as written until that very choice is changed. Returns
    /// `false` if the schema refused a value. The glass values are not the
    /// schema's and are written by `save`, into the file's text.
    pub(crate) fn write(&self, document: &mut ThemeDocument) -> bool {
        let held = Self::read(document);
        let mut accepted = true;
        if self.mode != held.mode {
            match self.mode {
                Some(EnzThemeMode::Light) => document.set_mode_preference(ModePreference::Light),
                Some(EnzThemeMode::Dark) => document.set_mode_preference(ModePreference::Dark),
                None => document.clear_mode_preference(),
            }
        }
        if self.colours != held.colours {
            for mode in MODES {
                match self.colours {
                    Colours::Scheme(index) => {
                        let Some(scheme) = SCHEMES.get(index) else {
                            return false;
                        };
                        for (role, color) in scheme.roles(mode) {
                            accepted &= document.set(role, mode, TokenValue::Color(color));
                        }
                    }
                    Colours::Desktop => {
                        for role in TINTED_ROLES.into_iter().chain(ACCENT_ROLES) {
                            let _ = document.clear(role, mode);
                        }
                    }
                    Colours::Custom => {}
                }
            }
        }
        let common = EnzThemeMode::Dark;
        let frame_held =
            self.frame == held.frame && (self.frame != Frame::Grain || self.grain == held.grain);
        if !frame_held {
            match self.frame {
                Frame::Glass(glass) => {
                    accepted &= document.set(
                        "window.frame",
                        common,
                        TokenValue::Enum(glass.token().to_owned()),
                    );
                }
                Frame::Solid => {
                    accepted &= document.set(
                        "window.frame",
                        common,
                        TokenValue::Enum(WindowFrame::Opaque.name().to_owned()),
                    );
                }
                Frame::Grain => {
                    let _ = document.clear("window.frame", common);
                }
            }
            if self.frame == Frame::Grain {
                accepted &= document.set(
                    "grain.intensity",
                    common,
                    TokenValue::Number(off_default(
                        self.grain.clamp(GRAIN.0, GRAIN.1),
                        SCHEMA_GRAIN,
                        0.002,
                    )),
                );
            } else {
                let _ = document.clear("grain.intensity", common);
            }
        }
        let [toolbar, sidebar, rail, tab] = SCHEMA_SIZES;
        for (path, value, was, (low, high), schema) in [
            ("window.radius", self.radius, held.radius, RADIUS, None),
            (
                "sizing.toolbar_height",
                self.toolbar,
                held.toolbar,
                (TOOLBAR.0, TOOLBAR.1),
                Some(toolbar),
            ),
            (
                "sizing.sidebar_width",
                self.sidebar,
                held.sidebar,
                (SIDEBAR.0, SIDEBAR.1),
                Some(sidebar),
            ),
            (
                "sizing.sidebar_min_width",
                self.rail,
                held.rail,
                (RAIL.0, RAIL.1),
                Some(rail),
            ),
            (
                "sizing.sidebar_row_height",
                self.tab,
                held.tab,
                (TAB.0, TAB.1),
                Some(tab),
            ),
        ] {
            match value {
                _ if value == was => {}
                Some(value) => {
                    let value = value.clamp(low, high);
                    let value =
                        schema.map_or(value, |schema| off_default(value, schema, OFF_DEFAULT));
                    accepted &= document.set(path, common, TokenValue::Number(value));
                }
                None => {
                    let _ = document.clear(path, common);
                }
            }
        }
        accepted
    }
}

/// The sizes of the browser's chrome under `theme`, and what its frame is
/// made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Metrics {
    /// The height of the top bar, with its padding.
    pub(crate) toolbar: f32,
    pub(crate) sidebar: f32,
    pub(crate) rail: f32,
    /// The height of a tab's row in the sidebar; the top strip's is 4 less.
    pub(crate) tab: f32,
    pub(crate) frame: Frame,
}

pub(crate) fn frame_grain(theme: &EnzTheme) -> enzui_theme::Grain {
    let mut grain = theme.grain;
    if grain.intensity == SCHEMA_GRAIN {
        grain.intensity = GRAIN.2;
    }
    grain
}

impl Metrics {
    pub(crate) fn of(theme: &EnzTheme) -> Self {
        // A sizing token moves the chrome only once a theme file has set it:
        // the schema's defaults describe the framework's shell, not this one.
        let chosen = |value: f32, schema: f32, (low, high, own): (f32, f32, f32)| {
            if (value - schema).abs() < OFF_DEFAULT / 2.0 {
                own
            } else {
                value.clamp(low, high).round()
            }
        };
        let sizing = &theme.sizing;
        let [toolbar, sidebar, rail, tab] = SCHEMA_SIZES;
        let frame = Frame::resolve(theme.window_frame, theme.grain.intensity);
        Self {
            toolbar: chosen(sizing.toolbar_height, toolbar, TOOLBAR),
            sidebar: chosen(sizing.sidebar_width, sidebar, SIDEBAR),
            rail: chosen(sizing.sidebar_min_width, rail, RAIL),
            tab: chosen(sizing.sidebar_row_height, tab, TAB),
            frame,
        }
    }
}

/// Reads the application theme file at `path`; a missing file is an empty
/// document.
pub(crate) fn load(path: &Path) -> Result<ThemeDocument, String> {
    use std::io::Read;
    let limit = enzui_core::theme_file::MAX_THEME_FILE_BYTES;
    match enzui_core::atomic_state::open_state_file_nofollow(path) {
        Ok(file) => {
            let mut text = String::new();
            file.take(limit + 1)
                .read_to_string(&mut text)
                .map_err(|_| "The browser's theme file could not be read.".to_owned())?;
            if text.len() as u64 > limit {
                return Err("The browser's theme file is too large. It was left as it is.".into());
            }
            ThemeDocument::parse(&text)
                .map_err(|_| "The browser's theme file is invalid. It was left as it is.".into())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(ThemeDocument::empty()),
        Err(_) => Err("The browser's theme file could not be opened.".into()),
    }
}

/// Saves `appearance` into the application theme file at `path`, as an edit
/// of what the file holds now: keys the popup does not manage, comments and
/// keys this build does not know stay.
pub(crate) fn save(path: &Path, appearance: &Appearance) -> Result<(), String> {
    let mut document = load(path)?;
    if !appearance.write(&mut document) {
        return Err("A theme value was out of range. Nothing was saved.".into());
    }
    let text = appearance.glass.written(&document.to_toml());
    let text = appearance.address.written(&text);
    // A file made here starts with the framework's header for the shared
    // theme, which this file is not.
    let text = match text.split_once("\nversion = ") {
        Some((header, rest))
            if !header.is_empty()
                && header
                    .lines()
                    .all(|line| line.starts_with("# enzUI") || line.starts_with("# Omitted")) =>
        {
            format!("{HEADER}version = {rest}")
        }
        _ => text,
    };
    let text = without_empty_tables(&text);
    enzui_core::theme_file::save_theme_atomic(path, &text)
        .map_err(|_| "The browser's theme file could not be saved.".into())
}
/// `text` without the tables a cleared choice left holding nothing. A table
/// header followed by a comment stays, since the comment may be about it.
fn without_empty_tables(text: &str) -> String {
    let header = |line: &str| {
        let line = line.trim();
        line.starts_with('[') && line.ends_with(']')
    };
    let lines: Vec<&str> = text.lines().collect();
    let mut kept = String::with_capacity(text.len());
    for (index, line) in lines.iter().enumerate() {
        let next = lines[index + 1..]
            .iter()
            .find(|line| !line.trim().is_empty());
        if header(line) && next.is_none_or(|next| header(next)) {
            continue;
        }
        kept.push_str(line);
        kept.push('\n');
    }
    if ThemeDocument::parse(&kept).is_ok() {
        kept
    } else {
        text.to_owned()
    }
}

const HEADER: &str = "# enzim Browser appearance. Only this browser reads this file.\n\
# Omitted values come from the desktop's theme (theme.toml beside it).\n";

/// Earlier Flatpak builds linked the desktop's theme file into the
/// sandbox's own config directory. The desktop theme now arrives through the
/// Settings portal and the file is no longer exposed, so such a link would
/// only point at a missing file. Only that exact link is removed.
pub(crate) fn remove_desktop_theme_link(config_home: &Path, home: &Path) -> std::io::Result<bool> {
    let shared = home.join(".config/enzui/theme.toml");
    let link = config_home.join("enzui/theme.toml");
    if !config_home.is_absolute() || !shared.is_absolute() || link == shared {
        return Ok(false);
    }
    match std::fs::symlink_metadata(&link) {
        Ok(existing) if !existing.file_type().is_symlink() => Ok(false),
        Ok(_) if std::fs::read_link(&link)? != shared => Ok(false),
        Ok(_) => std::fs::remove_file(&link).map(|()| true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// Where the browser's theme file is, once the application has an identity.
pub(crate) fn path() -> Option<std::path::PathBuf> {
    enzui_core::app_identity::declared()
        .and_then(|app| enzui_core::theme_file::ThemePaths::from_env().app_user_path(&app))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grain_is_the_default_and_frame_choices_survive_reload() {
        let mut document = ThemeDocument::empty();
        assert_eq!(Appearance::default().frame, Frame::Grain);
        assert_eq!(Appearance::read(&document).frame, Frame::Grain);
        assert_eq!(Appearance::read(&document).grain, 0.03);
        assert_eq!(frame_grain(&EnzTheme::dark()).intensity, 0.03);
        for frame in [
            Frame::Grain,
            Frame::Solid,
            Frame::Glass(Glass::Clear),
            Frame::Grain,
        ] {
            let values = Appearance {
                frame,
                ..Appearance::default()
            };
            assert!(values.write(&mut document));
            document = ThemeDocument::parse(&document.to_toml()).expect("saved theme");
            assert_eq!(Appearance::read(&document).frame, frame);
            for mut theme in [EnzTheme::light(), EnzTheme::dark()] {
                let mode = theme.mode();
                document.apply(&mut theme, mode);
                assert_eq!(Metrics::of(&theme).frame, frame);
            }
        }
    }

    #[test]
    fn saved_grain_strength_overrides_the_default() {
        let mut document = ThemeDocument::empty();
        assert!(
            Appearance {
                grain: 0.05,
                ..Appearance::default()
            }
            .write(&mut document)
        );
        assert_eq!(Appearance::read(&document).grain, 0.05);
        let mut theme = EnzTheme::light();
        document.apply(&mut theme, EnzThemeMode::Light);
        assert_eq!(frame_grain(&theme).intensity, 0.05);
    }

    #[test]
    fn old_desktop_theme_link_is_removed_and_own_files_stay() {
        let root = std::env::temp_dir().join(format!("enzim-theme-link-{}", std::process::id()));
        let home = root.join("home");
        let config = home.join(".var/app/dev.enzim.Browser/config");
        std::fs::create_dir_all(config.join("enzui")).expect("sandbox config");
        let link = config.join("enzui/theme.toml");
        assert!(!remove_desktop_theme_link(&config, &home).expect("nothing there"));
        std::os::unix::fs::symlink(home.join(".config/enzui/theme.toml"), &link).expect("old link");
        assert!(remove_desktop_theme_link(&config, &home).expect("removed"));
        assert!(std::fs::symlink_metadata(&link).is_err());
        // A link somewhere else and a theme the user put there stay.
        std::os::unix::fs::symlink(root.join("elsewhere.toml"), &link).expect("other link");
        assert!(!remove_desktop_theme_link(&config, &home).expect("other link kept"));
        std::fs::remove_file(&link).expect("unlink");
        std::fs::write(&link, "own").expect("own theme");
        assert!(!remove_desktop_theme_link(&config, &home).expect("own file kept"));
        assert_eq!(std::fs::read_to_string(&link).expect("own"), "own");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn chosen() -> Appearance {
        Appearance {
            mode: Some(EnzThemeMode::Light),
            colours: Colours::Scheme(5),
            frame: Frame::Glass(Glass::Clear),
            glass: GlassLook {
                tint: Some(0.35),
                edge: None,
                shine: Some(1.0),
            },
            address: AddressBar {
                height: Some(46.0),
                width: None,
            },
            grain: GRAIN.2,
            radius: Some(18.0),
            toolbar: Some(70.0),
            sidebar: Some(300.0),
            rail: Some(56.0),
            tab: Some(38.0),
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_as_a_theme_is_not_overwritten() {
        let scratch = crate::credentials::tests::Scratch::new();
        let path = scratch.path().with_file_name("broken.toml");
        std::fs::write(&path, "version = 1\n[light.palette\naccent = ").expect("broken file");
        assert!(save(&path, &chosen()).is_err());
        assert_eq!(
            std::fs::read_to_string(&path).expect("file"),
            "version = 1\n[light.palette\naccent = "
        );
    }
}
