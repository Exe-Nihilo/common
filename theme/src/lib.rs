//! The master theme, shared by every app that wants to match the desktop.
//!
//! Apps read one file: `~/.config/theme/current.json`. The shell writes it
//! from `~/.config/theme/themes/<name>.json` whenever you switch or edit a
//! theme. Colour schemes from Omarchy (`colors.toml`) are picked up as well.

pub mod json;

use json::Json;
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim().trim_start_matches('#').trim_start_matches("0x");
        if s.len() < 6 || !s.is_ascii() {
            return None;
        }
        let b = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).ok();
        Some(Self(b(0)?, b(2)?, b(4)?))
    }
    pub fn hex(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0, self.1, self.2)
    }
    pub fn mix(self, o: Self, t: f32) -> Self {
        let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
        Self(m(self.0, o.0), m(self.1, o.1), m(self.2, o.2))
    }
    /// Hue in degrees and saturation from 0 to 1.
    pub fn hue(self) -> (f32, f32) {
        let (r, g, b) = (self.0 as f32, self.1 as f32, self.2 as f32);
        let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
        let d = hi - lo;
        if d < 1.0 {
            return (0.0, 0.0);
        }
        let h = if hi == r { (g - b) / d } else if hi == g { 2.0 + (b - r) / d } else { 4.0 + (r - g) / d };
        ((h * 60.0).rem_euclid(360.0), d / hi)
    }
    /// Hue in degrees, saturation and brightness from 0 to 1.
    pub fn hsv(self) -> [f32; 3] {
        let (h, s) = self.hue();
        [h, s, self.0.max(self.1).max(self.2) as f32 / 255.0]
    }
    pub fn from_hsv([h, s, v]: [f32; 3]) -> Self {
        let part = |n: f32| {
            let k = (n + h / 60.0).rem_euclid(6.0);
            ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
        };
        Self(part(5.0), part(3.0), part(1.0))
    }
    /// A colour as people type it: #b48cff, b48cff, #fff or 180, 140, 255.
    pub fn typed(s: &str) -> Option<Self> {
        let s = s.trim();
        let hex = s.trim_start_matches('#');
        if hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            match hex.len() {
                6 => return Self::parse(hex),
                3 => return Self::parse(&hex.chars().flat_map(|c| [c, c]).collect::<String>()),
                _ => {}
            }
        }
        let s = s.trim_start_matches("rgb").trim_matches(['(', ')', ' ']);
        let n: Vec<u8> = s.split([',', ' ']).filter(|p| !p.is_empty()).map(|p| p.parse().ok()).collect::<Option<_>>()?;
        let [r, g, b] = n[..] else { return None };
        Some(Self(r, g, b))
    }
    /// How well one can be read on the other: 1 is not at all, 21 the most.
    pub fn contrast(self, o: Self) -> f32 {
        let light = |c: Self| {
            let part = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            part(c.0) * 0.2126 + part(c.1) * 0.7152 + part(c.2) * 0.0722
        };
        let (a, b) = (light(self), light(o));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    pub fn luma(self) -> f32 {
        (self.0 as f32 * 0.299 + self.1 as f32 * 0.587 + self.2 as f32 * 0.114) / 255.0
    }
}

/// What Windows puts behind see-through windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blur {
    None,
    Soft,
    Strong,
    /// Clear, thick glass that bends what is behind it. Programs that can't
    /// draw that use `Soft`.
    Glass,
}

/// Which colours app icons get.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconStyle {
    /// Each colour becomes the closest one of the theme, greys the accent.
    Palette,
    /// Everything becomes a shade of the accent.
    Accent,
    /// The same, but of the icon's own main colour.
    Own,
    Original,
    /// Simple symbols in the text colour. Programs without them use `Accent`.
    Lines,
    /// The same, each in the theme colour closest to the app's own.
    ColorLines,
    /// The same, each in the app's own main colour.
    OwnLines,
}

impl IconStyle {
    pub const ALL: [(Self, &str); 7] = [(Self::Palette, "palette"), (Self::Accent, "accent"), (Self::Own, "own"), (Self::Original, "original"), (Self::Lines, "lines"), (Self::ColorLines, "color lines"), (Self::OwnLines, "own lines")];
    pub fn lines(self) -> bool {
        matches!(self, Self::Lines | Self::ColorLines | Self::OwnLines)
    }
    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|s| s.0 == self).map_or("palette", |s| s.1)
    }
}

impl Blur {
    pub const ALL: [(Self, &str); 4] = [(Self::None, "none"), (Self::Soft, "soft"), (Self::Strong, "strong"), (Self::Glass, "glass")];
    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|b| b.0 == self).map_or("none", |b| b.1)
    }
}

/// One of the colours of a theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Background,
    Text,
    Accent,
    Accent2,
    Accent3,
    Selection,
    Cursor,
    IconTint,
    Ansi(usize),
}

impl Slot {
    pub const MAIN: [Self; 7] = [Self::Background, Self::Text, Self::Accent, Self::Accent2, Self::Accent3, Self::Selection, Self::Cursor];
    pub fn label(self) -> &'static str {
        const ANSI: [&str; 16] = ["Black", "Red", "Green", "Yellow", "Blue", "Purple", "Cyan", "White", "Light black", "Light red", "Light green", "Light yellow", "Light blue", "Light purple", "Light cyan", "Light white"];
        match self {
            Self::Background => "Background",
            Self::Text => "Text",
            Self::Accent => "Primary accent",
            Self::Accent2 => "Secondary accent",
            Self::Accent3 => "Tertiary accent",
            Self::Selection => "Selection",
            Self::Cursor => "Text cursor",
            Self::IconTint => "Icon colour",
            Self::Ansi(n) => ANSI[n % 16],
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    pub bg: Rgb,
    pub fg: Rgb,
    pub accent: Rgb,
    /// For headings, chosen values and the tab in front, and for small details.
    /// Both are picked from the other colours unless the file names them. The
    /// bar only uses the first.
    pub accent2: Rgb,
    pub accent3: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
    pub ansi: [Rgb; 16],
    /// Corner radius, border width and space between tiles, in pixels.
    pub radius: f32,
    pub border: f32,
    pub gap: f32,
    /// Window background: 1 is solid.
    pub opacity: f32,
    /// The same for windows of programs; None follows `opacity`.
    pub window_opacity: Option<f32>,
    /// And for windows without the keyboard; None is no different.
    pub unfocused_opacity: Option<f32>,
    pub blur: Blur,
    /// How app icons are recoloured: 0 leaves them alone, 1 is fully themed.
    pub icon_tint: Rgb,
    pub icon_style: IconStyle,
    pub icon_strength: f32,
    pub font: String,
    pub font_size: f32,
    /// The whole file, so sections other apps add survive a save.
    raw: Json,
}

const BUILTIN: &[(&str, &str)] = &[
    ("sanctum", "accent=b48cff cursor=ffd479 fg=dcd8e4 bg=19171d sel=4a3d6e 26232d ff6b81 8fd694 ffd479 7f9cff b48cff 5fd3d0 bab5c6 5d5769 ff8fa0 aef0b0 ffb86b a3b8ff d0b3ff 8ceeea f4f0fa"),
    ("arcanum", "accent=b48cff cursor=ffd479 fg=d8d0ea bg=14101f sel=4b3680 1f1930 ff6b81 8fd694 ffd479 7f9cff b48cff 5fd3d0 b9b0d0 5a4f78 ff8fa0 aef0b0 ffb86b a3b8ff d0b3ff 8ceeea f2ecff"),
    ("tokyo-night", "accent=7aa2f7 cursor=c0caf5 fg=a9b1d6 bg=1a1b26 sel=7aa2f7 32344a f7768e 9ece6a e0af68 7aa2f7 ad8ee6 449dab 787c99 444b6a ff7a93 b9f27c ff9e64 7da6ff bb9af7 0db9d7 acb0d0"),
    ("catppuccin", "accent=89b4fa cursor=f5e0dc fg=cdd6f4 bg=1e1e2e sel=89b4fa 45475a f38ba8 a6e3a1 f9e2af 89b4fa f5c2e7 94e2d5 bac2de 585b70 f38ba8 a6e3a1 fab387 89b4fa cba6f7 94e2d5 a6adc8"),
    ("gruvbox", "accent=7daea3 cursor=d4be98 fg=d4be98 bg=282828 sel=7daea3 3c3836 ea6962 a9b665 d8a657 7daea3 d3869b 89b482 d4be98 665c54 ea6962 a9b665 e78a4e 7daea3 d3869b 89b482 ddc7a1"),
    ("nord", "accent=81a1c1 cursor=d8dee9 fg=d8dee9 bg=2e3440 sel=81a1c1 3b4252 bf616a a3be8c ebcb8b 81a1c1 b48ead 88c0d0 e5e9f0 4c566a bf616a a3be8c d08770 81a1c1 b48ead 8fbcbb eceff4"),
    ("rose-pine", "accent=c4a7e7 cursor=e0def4 fg=e0def4 bg=191724 sel=c4a7e7 26233a eb6f92 9ccfd8 f6c177 31748f c4a7e7 ebbcba e0def4 6e6a86 eb6f92 9ccfd8 f6c177 31748f c4a7e7 ebbcba e0def4"),
    ("everforest", "accent=a7c080 cursor=d3c6aa fg=d3c6aa bg=2d353b sel=a7c080 475258 e67e80 a7c080 dbbc7f 7fbbb3 d699b6 83c092 d3c6aa 859289 e67e80 a7c080 e69875 7fbbb3 d699b6 83c092 d3c6aa"),
    ("catppuccin-latte", "accent=1e66f5 cursor=dc8a78 fg=4c4f69 bg=eff1f5 sel=1e66f5 bcc0cc d20f39 40a02b df8e1d 1e66f5 ea76cb 179299 5c5f77 acb0be d20f39 40a02b fe640b 1e66f5 8839ef 179299 6c6f85"),
];

fn builtin_toml(spec: &str) -> String {
    let (mut out, mut n) = (String::new(), 0);
    for word in spec.split(' ') {
        match word.split_once('=') {
            Some((k, v)) => {
                let k = match k {
                    "fg" => "foreground",
                    "bg" => "background",
                    "sel" => "selection_background",
                    k => k,
                };
                out += &format!("{k} = \"#{v}\"\n");
            }
            None => {
                out += &format!("color{n} = \"#{word}\"\n");
                n += 1;
            }
        }
    }
    out
}

/// Something a program tells in a small pop-up in its corner, or in that of the
/// screen. It never takes the keyboard and stays until it is closed. The `kit`
/// library shows one in a window of its own, Codex draws it itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notice {
    pub title: String,
    pub text: String,
    /// What can be done about it. Empty: nothing.
    pub button: String,
    /// Something is being done that takes a while.
    pub busy: bool,
    /// Something went wrong.
    pub bad: bool,
}

impl Notice {
    /// Before the scale of the screen: how wide it is, the room inside, and how
    /// far it stays from the corner.
    pub const WIDTH: f32 = 340.0;
    pub const PAD: f32 = 14.0;
    pub const AWAY: f32 = 16.0;
}

/// How to draw a tab. It has round corners at the top and stands on a line. The
/// one in front opens into the page below: its fill runs out towards the bottom
/// and the line stops at its feet. Colours come with their strength, sizes are
/// before the scale of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tab {
    pub top: (Rgb, f32),
    pub bottom: (Rgb, f32),
    pub edge: (Rgb, f32),

    /// How far the feet curve out onto the line.
    pub foot: f32,
    /// How much lower it is than the one in front.
    pub drop: f32,
    pub text: Rgb,
    pub radius: f32,
}

impl Default for Theme {
    fn default() -> Self {
        Self::from_omarchy(BUILTIN[0].0, &builtin_toml(BUILTIN[0].1)).expect("built-in theme is valid")
    }
}

impl Theme {
    /// Only the background and foreground colours are required.
    pub fn from_json(text: &str) -> Option<Self> {
        let raw = Json::parse(text.trim_start_matches('\u{feff}'))?;
        let c = raw.get("colors");
        let color = |k: &str| c.get(k).str().and_then(Rgb::parse);
        let (bg, fg) = (color("background")?, color("foreground")?);
        let mut ansi = [fg; 16];
        for i in 0..16 {
            let normal = if i >= 8 { ansi[i - 8] } else { fg };
            ansi[i] = c.get("ansi").arr().get(i).and_then(|v| v.str()).and_then(Rgb::parse).unwrap_or(normal);
        }
        let accent = color("accent").unwrap_or(ansi[4]);
        let num = |a: &str, b: &str, default: f64, min: f64, max: f64| raw.get(a).get(b).float().unwrap_or(default).clamp(min, max) as f32;
        let blur = raw.get("background").get("blur").str().unwrap_or("strong");
        let style = raw.get("icons").get("style").str().unwrap_or("palette");
        let named = |keys: [&str; 2]| keys.iter().find_map(|k| color(k));
        let (second, third) = (named(["accent2", "secondary"]), named(["accent3", "tertiary"]));
        let mut t = Self {
            name: raw.get("name").str().unwrap_or("custom").to_owned(),
            bg,
            fg,
            accent,
            accent2: accent,
            accent3: accent,
            cursor: color("cursor").unwrap_or(fg),
            selection: color("selection").unwrap_or(accent),
            ansi,
            radius: num("shape", "radius", 0.0, 0.0, 32.0),
            border: num("shape", "border", 2.0, 0.0, 8.0),
            gap: num("shape", "gap", 8.0, 0.0, 40.0),
            opacity: num("background", "opacity", 0.8, 0.0, 1.0),
            unfocused_opacity: raw.get("background").get("unfocused_opacity").float().map(|o| o.clamp(0.0, 1.0) as f32),
            window_opacity: raw.get("background").get("window_opacity").float().map(|o| o.clamp(0.0, 1.0) as f32),
            blur: Blur::ALL.iter().find(|b| b.1 == blur).map_or(Blur::Strong, |b| b.0),
            icon_tint: raw.get("icons").get("tint").str().and_then(Rgb::parse).unwrap_or(accent),
            icon_style: IconStyle::ALL.iter().find(|s| s.1 == style).map_or(IconStyle::Palette, |s| s.0),
            icon_strength: num("icons", "strength", 1.0, 0.0, 1.0),
            font: raw.get("font").get("family").str().unwrap_or("Cascadia Code").to_owned(),
            font_size: num("font", "size", 13.0, 8.0, 32.0),
            raw,
        };
        t.accent2 = second.unwrap_or_else(|| t.second());
        t.accent3 = third.unwrap_or_else(|| t.third());
        Some(t)
    }

    /// The colour that goes with the accent when the theme doesn't say: the
    /// cursor's, or else a warm one, as long as it is clearly different.
    pub fn second(&self) -> Rgb {
        let a = &self.ansi;
        let other = |c: &&Rgb| c.hue().1 >= 0.25 && apart(**c, self.accent) >= 60.0;
        *[&self.cursor, &a[11], &a[5], &a[3], &a[6], &a[2], &a[4]].into_iter().find(other).unwrap_or(&self.accent)
    }

    /// The same for the third: clearly different from both, and rather cool.
    pub fn third(&self) -> Rgb {
        let a = &self.ansi;
        let other = |c: &&Rgb| c.hue().1 >= 0.2 && apart(**c, self.accent) >= 40.0 && apart(**c, self.accent2) >= 40.0;
        *[&a[6], &a[2], &a[4], &a[5], &a[3], &a[11], &self.cursor].into_iter().find(other).unwrap_or(&self.accent2)
    }

    pub fn color(&self, s: Slot) -> Rgb {
        match s {
            Slot::Background => self.bg,
            Slot::Text => self.fg,
            Slot::Accent => self.accent,
            Slot::Accent2 => self.accent2,
            Slot::Accent3 => self.accent3,
            Slot::Selection => self.selection,
            Slot::Cursor => self.cursor,
            Slot::IconTint => self.icon_tint,
            Slot::Ansi(n) => self.ansi[n % 16],
        }
    }
    /// What a colour is while nobody chose one, if it has such a thing.
    pub fn automatic(&self, s: Slot) -> Option<Rgb> {
        match s {
            Slot::Accent2 => Some(self.second()),
            Slot::Accent3 => Some(self.third()),
            Slot::IconTint => Some(self.accent),
            _ => None,
        }
    }
    /// Changes a colour. Others that only followed it still do.
    pub fn set_color(&mut self, s: Slot, c: Rgb) {
        let (second, third) = (self.accent2 == self.second(), self.accent3 == self.third());
        // Those that were the same as the primary accent go along with it.
        let along = [self.accent2, self.accent3, self.icon_tint, self.selection].map(|c| c == self.accent);
        *match s {
            Slot::Background => &mut self.bg,
            Slot::Text => &mut self.fg,
            Slot::Accent => &mut self.accent,
            Slot::Accent2 => &mut self.accent2,
            Slot::Accent3 => &mut self.accent3,
            Slot::Selection => &mut self.selection,
            Slot::Cursor => &mut self.cursor,
            Slot::IconTint => &mut self.icon_tint,
            Slot::Ansi(n) => &mut self.ansi[n % 16],
        } = c;
        if s == Slot::Accent {
            for (_, o) in along.iter().zip([&mut self.accent2, &mut self.accent3, &mut self.icon_tint, &mut self.selection]).filter(|a| *a.0) {
                *o = c;
            }
        }
        if second && s != Slot::Accent2 {
            self.accent2 = self.second();
        }
        if third && s != Slot::Accent3 {
            self.accent3 = self.third();
        }
    }
    /// Every different colour, to choose from.
    pub fn colors(&self) -> Vec<Rgb> {
        let mut v = vec![];
        for c in [self.accent, self.accent2, self.accent3, self.cursor, self.selection].iter().chain(&self.ansi[1..7]).chain(&self.ansi[9..15]).chain([&self.fg, &self.ansi[7], &self.ansi[8], &self.ansi[0], &self.bg]) {
            if !v.contains(c) {
                v.push(*c);
            }
        }
        v
    }

    pub fn from_omarchy(name: &str, toml: &str) -> Option<Self> {
        let get = |want: &str| {
            toml.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| k.trim() == want).and_then(|(_, v)| {
                let v = v.trim();
                let quote = v.chars().next().filter(|c| matches!(c, '"' | '\''))?;
                Rgb::parse(v[1..].split(quote).next()?)
            })
        };
        let hex = |c: Rgb| Json::from(c.hex());
        let (bg, fg) = (get("background")?, get("foreground")?);
        let mut j = Json::Null;
        j.set(&["name"], name.into());
        j.set(&["colors", "background"], hex(bg));
        j.set(&["colors", "foreground"], hex(fg));
        for (to, from) in [("accent", "accent"), ("accent2", "accent2"), ("accent3", "accent3"), ("cursor", "cursor"), ("selection", "selection_background")] {
            if let Some(c) = get(from) {
                j.set(&["colors", to], hex(c));
            }
        }
        let ansi: Vec<Json> = (0..16).map(|i| hex(get(&format!("color{i}")).or_else(|| get(&format!("color{}", i % 8))).unwrap_or(fg))).collect();
        j.set(&["colors", "ansi"], Json::Arr(ansi));
        // Parsed twice so defaults are written out and easy to find and edit.
        let t = Self::from_json(&j.write())?;
        Self::from_json(&t.to_json())
    }

    pub fn to_json(&self) -> String {
        let mut j = self.raw.clone();
        let hex = |c: Rgb| Json::from(c.hex());
        // Two decimals, so 0.8 isn't written as 0.800000011920929.
        let n = |v: f32| Json::Num((v as f64 * 100.0).round() / 100.0);
        j.set(&["name"], self.name.as_str().into());
        for (k, c) in [("background", self.bg), ("foreground", self.fg), ("accent", self.accent), ("cursor", self.cursor), ("selection", self.selection)] {
            j.set(&["colors", k], hex(c));
        }
        j.set(&["colors", "ansi"], Json::Arr(self.ansi.iter().map(|c| hex(*c)).collect()));
        j.set(&["shape", "radius"], n(self.radius));
        j.set(&["shape", "border"], n(self.border));
        j.set(&["shape", "gap"], n(self.gap));
        j.set(&["background", "opacity"], n(self.opacity));
        if let Some(o) = self.window_opacity {
            j.set(&["background", "window_opacity"], n(o));
        }
        if let Some(o) = self.unfocused_opacity {
            j.set(&["background", "unfocused_opacity"], n(o));
        }
        j.set(&["background", "blur"], self.blur.name().into());
        // These follow the others unless the file names them.
        if self.accent2 != self.second() {
            j.set(&["colors", "accent2"], hex(self.accent2));
        } else {
            ["accent2", "secondary"].iter().for_each(|k| j.remove(&["colors", k]));
        }
        if self.accent3 != self.third() {
            j.set(&["colors", "accent3"], hex(self.accent3));
        } else {
            ["accent3", "tertiary"].iter().for_each(|k| j.remove(&["colors", k]));
        }
        if self.icon_tint != self.accent {
            j.set(&["icons", "tint"], hex(self.icon_tint));
        } else {
            j.remove(&["icons", "tint"]);
        }
        j.set(&["icons", "style"], self.icon_style.name().into());
        j.set(&["icons", "strength"], n(self.icon_strength));
        j.set(&["font", "family"], self.font.as_str().into());
        j.set(&["font", "size"], n(self.font_size));
        j.pretty()
    }

    fn to_omarchy(&self) -> String {
        let mut s = format!("accent = \"{}\"\naccent2 = \"{}\"\naccent3 = \"{}\"\ncursor = \"{}\"\nforeground = \"{}\"\nbackground = \"{}\"\nselection_background = \"{}\"\n\n", self.accent.hex(), self.accent2.hex(), self.accent3.hex(), self.cursor.hex(), self.fg.hex(), self.bg.hex(), self.selection.hex());
        for (i, c) in self.ansi.iter().enumerate() {
            s += &format!("color{i} = \"{}\"\n", c.hex());
        }
        s
    }

    pub fn is_light(&self) -> bool {
        self.bg.luma() > self.fg.luma()
    }
    pub fn surface(&self) -> Rgb {
        self.bg.mix(self.fg, 0.05)
    }
    pub fn raised(&self) -> Rgb {
        self.bg.mix(self.fg, 0.11)
    }
    pub fn line(&self) -> Rgb {
        self.bg.mix(self.fg, 0.2)
    }
    pub fn muted(&self) -> Rgb {
        self.bg.mix(self.fg, 0.55)
    }

    /// How much of the background colour covers what is behind. Glass stays
    /// clearer at the same setting, but is solid at the end as well.
    pub fn cover(&self) -> f32 {
        let o = self.opacity;
        if self.blur == Blur::Glass { o * (0.42 + 0.58 * o * o) } else { o }
    }

    /// The same for a whole window, exactly as set: a window is read for
    /// longer than a menu, and over anything.
    pub fn window(&self) -> f32 {
        self.window_opacity.unwrap_or(self.opacity)
    }
    pub fn unfocused(&self) -> f32 {
        self.unfocused_opacity.unwrap_or(self.window())
    }
    /// The theme for drawing a window that has the keyboard, or hasn't.
    pub fn seen(&self, focused: bool) -> Self {
        let o = if focused { self.window() } else { self.unfocused() };
        Self { window_opacity: Some(o), ..self.clone() }
    }
    /// Whether a window ever shows what is behind it.
    pub fn see_through(&self) -> bool {
        self.window().min(self.unfocused()) < 1.0
    }
    /// What a pane adds on top of its window.
    pub fn pane(&self) -> f32 {
        self.window() * 0.6
    }

    // Colour and strength of parts that lie on a background. On glass they
    // are a little light, so what is behind stays visible.

    /// The chosen row, tab or file.
    pub fn picked(&self) -> (Rgb, f32) {
        if self.blur == Blur::Glass { (self.fg.mix(self.accent, 0.4), 0.12) } else { (self.bg.mix(self.selection, 0.35), 1.0) }
    }
    /// What the mouse is on.
    pub fn hover(&self) -> (Rgb, f32) {
        if self.blur == Blur::Glass { (self.fg.mix(self.accent, 0.4), 0.07) } else { (self.raised(), 1.0) }
    }
    /// A tab. `on` is how much it is the one in front and `over` how much the
    /// mouse is on it, from 0 to 1, so programs can fade between them.
    pub fn tab(&self, on: f32, over: f32) -> Tab {
        let blend = |a: (Rgb, f32), b: (Rgb, f32), k: f32| (a.0.mix(b.0, k), a.1 + (b.1 - a.1) * k);
        let glass = self.blur == Blur::Glass;
        let (top, bottom, edge) = if glass {
            // Without the accent: a tint of it turns muddy over what shines through.
            ((self.fg, 0.05), (self.fg, 0.0), (Self::edge_color(self.line()), 0.2))
        } else {
            ((self.bg.mix(self.fg, 0.04), 1.0), (self.bg, 1.0), (self.line(), 1.0))
        };
        // At rest it is only an outline, and the mouse brings less than the front has.
        let rest = (top.0, top.1 * 0.7 * over);
        let quiet = if glass { self.quiet() } else { self.muted() };
        Tab {
            top: blend(rest, top, on),
            bottom: blend(rest, bottom, on),
            edge: (edge.0, edge.1 * (0.4 + 0.6 * on)),
            foot: 5.0 * on,
            drop: 3.0 * (1.0 - on),
            text: quiet.mix(self.fg, on.max(over * 0.6)),
            radius: (self.radius * 0.6).min(10.0),
        }
    }
    /// The line that tabs stand on, the same as the edge of the one in front.
    pub fn tab_line(&self) -> (Rgb, f32) {
        self.tab(1.0, 0.0).edge
    }
    /// Where something can be typed.
    pub fn field(&self) -> (Rgb, f32) {
        if self.blur == Blur::Glass { (self.fg, 0.06) } else { (self.surface(), 0.6) }
    }

    /// Light on the edge of glass, `away` from the top left corner, before
    /// the scale of the screen.
    pub fn edge_light(away: f32) -> f32 {
        0.09 + 0.3 * (-away / 90.0).exp()
    }
    pub fn edge_color(edge: Rgb) -> Rgb {
        Rgb(255, 255, 255).mix(edge, 0.3)
    }

    /// Quiet text that stays readable when the background shows through.
    pub fn quiet(&self) -> Rgb {
        self.bg.mix(self.fg, 0.55 + 0.4 * (1.0 - self.cover()))
    }

    /// The icon treatment: drop all colour, then put the theme's back in.
    /// `l` is how bright the result should be, normally the colour's own
    /// brightness. Dark parts go towards the background, mid tones carry the
    /// colour and only real highlights go towards the text colour.
    pub fn icon(&self, c: Rgb, l: f32) -> Rgb {
        if self.icon_style == IconStyle::Original {
            return c;
        }
        let (dark, light) = if self.is_light() { (self.fg, self.bg) } else { (self.bg, self.fg) };
        let tint = self.tint(c);
        let themed = if l < 0.5 { dark.mix(tint, 0.2 + l * 1.6) } else { tint.mix(light.mix(Rgb(255, 255, 255), 0.4), ((l - 0.5) * 2.0).powf(1.6) * 0.92) };
        c.mix(themed, self.icon_strength)
    }

    /// An icon's main colour, as bright or dark as it takes to be seen on the
    /// background. Icons without one get the text colour.
    pub fn own_tint(&self, own: Option<Rgb>) -> Rgb {
        let Some(c) = own.filter(|c| c.hue().1 >= 0.2) else { return self.fg };
        let (light, seen) = (self.is_light(), 0.45);
        let good = |c: Rgb| if light { c.luma() <= 1.0 - seen } else { c.luma() >= seen };
        // Full strength first, then towards black or white, but no further
        // than needed, so that it stays the same colour.
        let hi = c.0.max(c.1).max(c.2).max(1) as f32;
        let full = |v: u8| (v as f32 * 255.0 / hi).round() as u8;
        let end = if light { Rgb(0, 0, 0) } else { Rgb(255, 255, 255) };
        let strong = if light { c } else { Rgb(full(c.0), full(c.1), full(c.2)) };
        (0..=10).map(|k| c.mix(strong, k as f32 / 10.0)).chain((1..=20).map(|k| strong.mix(end, k as f32 / 20.0))).find(|c| good(*c)).unwrap_or(end)
    }

    /// Theme colours to tell apps apart. Not the accent: with that, an icon
    /// looks like it has no colour of its own.
    fn app_palette(&self) -> Vec<Rgb> {
        let mut v: Vec<Rgb> = vec![];
        for c in self.ansi[1..7].iter().chain([&self.ansi[11]]) {
            if c.hue().1 > 0.15 && apart(*c, self.accent) > 14.0 && v.iter().all(|o| apart(*c, *o) > 10.0) {
                v.push(*c);
            }
        }
        if v.len() < 3 { self.ansi[1..7].to_vec() } else { v }
    }

    /// A colour for each app, close to its own where possible, and spread so
    /// that no colour is used much more than others. The first `fixed` choose
    /// first, so theirs don't depend on the rest.
    pub fn app_colors(&self, own: &[Option<Rgb>], fixed: usize) -> Vec<Rgb> {
        let p = self.app_palette();
        let far = |c: Option<Rgb>, to: Rgb| c.filter(|c| c.hue().1 >= 0.2).map_or(60.0, |c| apart(c, to));
        let mut used = vec![0f32; p.len()];
        let mut out = vec![self.icon_tint; own.len()];
        // Those with a clear match go before those that don't mind.
        let mut order: Vec<usize> = (0..own.len()).collect();
        order.sort_by_key(|i| (*i >= fixed, p.iter().map(|c| far(own[*i], *c) as i32).min()));
        for i in order {
            let cost = |k: usize| far(own[i], p[k]) + used[k] * 65.0;
            let best = (0..p.len()).min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap_or(0);
            used[best] += 1.0;
            out[i] = p[best];
        }
        out
    }

    /// The theme colour that stands in for `c`.
    pub fn tint(&self, c: Rgb) -> Rgb {
        let (hue, sat) = c.hue();
        if !matches!(self.icon_style, IconStyle::Palette | IconStyle::ColorLines) || sat < 0.12 {
            return self.icon_tint;
        }
        // Neighbouring colours blend, so gradients stay smooth.
        let (mut sum, mut all) = ([0f32; 3], 0f32);
        for p in self.ansi[1..7].iter().chain([&self.ansi[11], &self.accent]) {
            let (h, s) = p.hue();
            let d = (h - hue).abs().min(360.0 - (h - hue).abs());
            let w = s * (-(d / 22.0).powi(2)).exp() + 1e-6;
            for (a, b) in sum.iter_mut().zip([p.0, p.1, p.2]) {
                *a += b as f32 * w;
            }
            all += w;
        }
        let near = Rgb((sum[0] / all) as u8, (sum[1] / all) as u8, (sum[2] / all) as u8);
        self.icon_tint.mix(near, ((sat - 0.12) * 4.0).min(1.0))
    }
}

/// How far apart two hues are, in degrees.
fn apart(a: Rgb, b: Rgb) -> f32 {
    let d = (a.hue().0 - b.hue().0).abs();
    d.min(360.0 - d)
}

pub fn home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default()
}

/// The shared theme folder. `MASTER_THEME_ROOT` points tests somewhere else.
#[derive(Clone, Debug)]
pub struct Store {
    dir: PathBuf,
    omarchy: PathBuf,
}

impl Store {
    pub fn new() -> Self {
        match std::env::var_os("MASTER_THEME_ROOT") {
            Some(r) => Self::at(Path::new(&r)),
            None => Self::at(&home().join(".config")),
        }
    }
    pub fn at(config: &Path) -> Self {
        Self { dir: config.join("theme"), omarchy: config.join("omarchy") }
    }
    pub fn current_file(&self) -> PathBuf {
        self.dir.join("current.json")
    }
    pub fn file(&self, name: &str) -> PathBuf {
        self.dir.join("themes").join(format!("{name}.json"))
    }

    pub fn list(&self) -> Vec<String> {
        let entries = |p: PathBuf| fs::read_dir(p).into_iter().flatten().flatten();
        let mut names: Vec<String> = entries(self.dir.join("themes")).filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(str::to_owned)).collect();
        names.extend(entries(self.omarchy.join("themes")).filter(|e| e.path().join("colors.toml").is_file()).filter_map(|e| e.file_name().into_string().ok()));
        names.sort();
        names.dedup();
        names
    }

    pub fn load(&self, name: &str) -> Option<Theme> {
        if name.is_empty() || name.contains(['/', '\\', ':']) {
            return None;
        }
        let mut t = match fs::read_to_string(self.file(name)) {
            Ok(s) => Theme::from_json(&s)?,
            Err(_) => Theme::from_omarchy(name, &fs::read_to_string(self.omarchy.join("themes").join(name).join("colors.toml")).ok()?)?,
        };
        t.name = name.to_owned();
        Some(t)
    }

    /// On Omarchy itself, its own files stay in charge.
    pub fn current(&self) -> Option<Theme> {
        if cfg!(windows)
            && let Ok(s) = fs::read_to_string(self.current_file())
        {
            return Theme::from_json(&s);
        }
        let name = fs::read_to_string(self.omarchy.join("current/theme.name")).unwrap_or_default();
        Theme::from_omarchy(name.trim(), &fs::read_to_string(self.omarchy.join("current/theme/colors.toml")).ok()?)
    }

    /// Adds the starter themes on first use. Never replaces existing files.
    pub fn seed(&self) -> io::Result<()> {
        if !cfg!(windows) {
            return Ok(());
        }
        fs::create_dir_all(self.dir.join("themes"))?;
        // The look used to be called arcanum. Whoever used it moves along and
        // keeps their own corners, opacity and font.
        if !self.file("sanctum").exists()
            && let Some(old) = self.current().filter(|t| t.name == "arcanum" && self.current_file().exists())
        {
            let new = Theme::default();
            let t = Theme { bg: new.bg, fg: new.fg, accent: new.accent, accent2: new.accent2, accent3: new.accent3, cursor: new.cursor, selection: new.selection, ansi: new.ansi, icon_tint: new.icon_tint, name: new.name, ..old };
            self.save(&t)?;
        }
        for (name, spec) in BUILTIN {
            if !self.file(name).exists() {
                let t = Theme::from_omarchy(name, &builtin_toml(spec)).unwrap_or_default();
                write(&self.file(name), &t.to_json())?;
            }
        }
        if !self.current_file().exists() {
            // Carry over the theme picked before this file existed.
            let old = fs::read_to_string(self.omarchy.join("current/theme.name")).unwrap_or_default();
            let t = self.load(old.trim()).unwrap_or_default();
            self.publish(&t)?;
        }
        Ok(())
    }

    /// Makes `name` the theme of every app that follows the shared file.
    pub fn set(&self, name: &str) -> io::Result<()> {
        if !cfg!(windows) {
            let ok = std::process::Command::new("omarchy-theme-set").arg(name).status()?.success();
            return if ok { Ok(()) } else { Err(io::Error::other("omarchy-theme-set failed")) };
        }
        let t = self.load(name).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, format!("theme {name} is missing or has a mistake in it")))?;
        self.publish(&t)
    }

    /// The colours a theme that comes with the shell started out with.
    pub fn original(name: &str) -> Option<Theme> {
        BUILTIN.iter().find(|b| b.0 == name).and_then(|(n, spec)| Theme::from_omarchy(n, &builtin_toml(spec)))
    }

    /// Gives a theme another name. A shipped one is there again after the next start.
    pub fn rename(&self, t: &Theme, to: &str) -> io::Result<Theme> {
        let bad = to.trim() != to || to.is_empty() || to.ends_with('.') || to.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|']);
        if bad || self.file(to).exists() {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "that name can't be used"));
        }
        let new = Theme { name: to.to_owned(), ..t.clone() };
        if self.file(&t.name).exists() {
            fs::rename(self.file(&t.name), self.file(to))?;
        }
        self.save(&new)?;
        Ok(new)
    }

    pub fn publish(&self, t: &Theme) -> io::Result<()> {
        write(&self.current_file(), &t.to_json())?;
        // Keep the Omarchy copy in step for tools that only know that format.
        let old = self.omarchy.join("current/theme");
        if old.is_dir() {
            write(&old.join("colors.toml"), &t.to_omarchy())?;
            write(&self.omarchy.join("current/theme.name"), &t.name)?;
        }
        Ok(())
    }

    /// Saves an edited theme under its own name and makes it current.
    pub fn save(&self, t: &Theme) -> io::Result<()> {
        write(&self.file(&t.name), &t.to_json())?;
        self.publish(t)
    }
}

impl Default for Store {
    fn default() -> Self {
        Self::new()
    }
}

/// Swapped in with a rename so no app ever reads a half-written file.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".new");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}

pub struct Live {
    pub theme: Theme,
    pub store: Store,
    checked: Instant,
}

impl Live {
    pub const EVERY: Duration = Duration::from_millis(300);

    pub fn start(store: Store) -> Self {
        Self { theme: store.current().unwrap_or_default(), store, checked: Instant::now() }
    }

    /// Cheap enough to call every frame. True when the look changed. A file
    /// with a mistake in it keeps the old theme.
    pub fn poll(&mut self) -> bool {
        if self.checked.elapsed() < Self::EVERY {
            return false;
        }
        self.checked = Instant::now();
        match self.store.current() {
            Some(t) if t != self.theme => {
                self.theme = t;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opacity_reaches_solid_and_windows_have_their_own() {
        let mut t = Theme { blur: Blur::Glass, opacity: 1.0, window_opacity: None, ..Theme::default() };
        assert_eq!((t.cover(), t.window()), (1.0, 1.0));
        t.opacity = 0.6;
        assert!(t.cover() < 0.4 && t.window() == 0.6);
        assert!(!t.to_json().contains("window_opacity"));
        t.window_opacity = Some(0.85);
        let back = Theme::from_json(&t.to_json()).unwrap();
        assert_eq!((back.window(), back.unfocused(), back.opacity), (0.85, 0.85, 0.6));
        t.window_opacity = Some(1.0);
        assert!(!t.see_through());
        t.unfocused_opacity = Some(0.5);
        let back = Theme::from_json(&t.to_json()).unwrap();
        assert!(back.see_through() && back.seen(true).window() == 1.0 && back.seen(false).window() == 0.5);
        assert!(back.seen(false).pane() < back.seen(true).pane());
    }

    #[test]
    fn the_tab_in_front_stands_out() {
        for blur in [Blur::None, Blur::Glass] {
            for (name, _) in BUILTIN {
                let t = Theme { blur, ..Store::original(name).unwrap() };
                let (front, over, rest) = (t.tab(1.0, 0.0), t.tab(0.0, 1.0), t.tab(0.0, 0.0));
                assert!(front.text == t.fg && rest.text != t.fg, "{name}");
                assert!(rest.top.1 < over.top.1 && over.top.1 < front.top.1, "{name}");
                assert_eq!((rest.top.1, rest.foot, front.drop), (0.0, 0.0, 0.0));
                assert!(rest.edge.1 < front.edge.1 && t.tab_line() == front.edge && rest.drop > 0.0);
                // It opens into the page: nothing of its own is left at the bottom.
                assert!(front.bottom.1 == 0.0 || front.bottom == (t.bg, 1.0), "{name}");
            }
        }
    }

    #[test]
    fn the_second_accent_stands_out() {
        for (name, _) in BUILTIN {
            let t = Store::original(name).unwrap();
            assert!(apart(t.accent, t.accent2) >= 60.0, "{name}: {:?} {:?}", t.accent, t.accent2);
            assert!(apart(t.accent3, t.accent) >= 40.0 && apart(t.accent3, t.accent2) >= 40.0, "{name}: {:?}", t.accent3);
            assert!(!t.to_json().contains("accent2") && !t.to_json().contains("accent3"), "automatic ones aren't written down");
        }
        let mut t = Theme::default();
        // Chosen by hand it stays, also through a file and when the accent changes.
        t.set_color(Slot::Accent2, Rgb(1, 200, 3));
        t.set_color(Slot::Accent, Rgb(10, 20, 250));
        let again = Theme::from_json(&t.to_json()).unwrap();
        assert_eq!((again.accent2, again.accent, again.icon_tint), (Rgb(1, 200, 3), Rgb(10, 20, 250), Rgb(10, 20, 250)));
        // Back to automatic, it follows the accent again.
        let mut t = again;
        t.set_color(Slot::Accent2, t.second());
        t.set_color(Slot::IconTint, Rgb(9, 9, 9));
        t.set_color(Slot::IconTint, t.accent);
        assert!(!t.to_json().contains("accent2") && !t.to_json().contains("tint"));
        t.set_color(Slot::Accent, t.accent2);
        assert!(apart(t.accent, t.accent2) >= 60.0);
        assert_eq!(Theme::from_json(r##"{"colors":{"background":"#000000","foreground":"#ffffff","secondary":"#123456"}}"##).unwrap().accent2, Rgb(0x12, 0x34, 0x56));
    }

    #[test]
    fn a_theme_can_use_one_accent_for_everything() {
        let mut t = Theme::default();
        t.set_color(Slot::Accent2, t.accent);
        t.set_color(Slot::Accent3, t.accent);
        // It stays that way in the file and when the primary changes.
        let mut t = Theme::from_json(&t.to_json()).unwrap();
        assert_eq!((t.accent2, t.accent3), (t.accent, t.accent));
        t.set_color(Slot::Accent, Rgb(30, 200, 90));
        let t = Theme::from_json(&t.to_json()).unwrap();
        assert_eq!((t.accent, t.accent2, t.accent3), (Rgb(30, 200, 90), Rgb(30, 200, 90), Rgb(30, 200, 90)));
    }

    #[test]
    fn colours_can_be_mixed_and_typed() {
        for c in [Rgb(0, 0, 0), Rgb(255, 255, 255), Rgb(180, 140, 255), Rgb(255, 0, 3), Rgb(12, 200, 90), Rgb(20, 16, 31), Rgb(0, 255, 255)] {
            assert_eq!(Rgb::from_hsv(c.hsv()), c);
            assert_eq!(Rgb::typed(&c.hex()), Some(c));
            assert_eq!(Rgb::typed(&format!(" rgb({}, {}, {})", c.0, c.1, c.2)), Some(c));
        }
        assert_eq!(Rgb::typed("fb0"), Some(Rgb(255, 187, 0)));
        for bad in ["", "#12", "b48cf", "red", "300 1 1", "#b48cff0", "äöü"] {
            assert_eq!(Rgb::typed(bad), None, "{bad}");
        }
        assert!(Rgb(0, 0, 0).contrast(Rgb(255, 255, 255)) > 20.9 && Rgb(9, 9, 9).contrast(Rgb(9, 9, 9)) == 1.0);
    }

    #[test]
    fn themes_can_be_renamed() {
        let dir = std::env::temp_dir().join(format!("theme-names-{}", std::process::id()));
        let store = Store::at(&dir);
        store.seed().unwrap();
        let t = store.load("nord").unwrap();
        for bad in ["", " x", "a/b", "gruvbox", "what?", "nord"] {
            assert!(store.rename(&t, bad).is_err(), "{bad}");
        }
        let new = store.rename(&t, "my nord").unwrap();
        assert!(!store.file("nord").exists() && store.load("my nord").unwrap().bg == t.bg);
        assert_eq!(store.current().unwrap().name, new.name);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn every_app_gets_a_colour_in_every_theme() {
        let dir = std::env::temp_dir().join(format!("theme-colours-{}", std::process::id()));
        let store = Store::at(&dir);
        store.seed().unwrap();
        // Many blue ones, a purple, a grey, and one without an icon.
        let own: Vec<_> = ["#fe400c", "#21455d", "#5864f6", "#4577bb", "#c2c2c2", "#f6c236", "#7e69bb", "#236dfe", "#fe1362", "#19294e"].iter().map(|c| Rgb::parse(c)).chain([None]).collect();
        assert!(store.list().len() > 3);
        for name in store.list() {
            let t = store.load(&name).unwrap();
            let v = t.app_colors(&own, 9);
            let most = v.iter().map(|c| v.iter().filter(|d| *d == c).count()).max().unwrap();
            assert!(v.iter().all(|c| *c != t.accent && c.hue().1 > 0.1), "{name}");
            assert!(most <= 4, "{name}: {most} have the same colour");
            // What opens later changes nothing for those on the bar.
            assert_eq!(v[..9], t.app_colors(&own[..9], 9)[..], "{name}");
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn files_round_trip_and_keep_unknown_sections() {
        for (name, spec) in BUILTIN {
            let t = Theme::from_omarchy(name, &builtin_toml(spec)).unwrap();
            assert_eq!(Theme::from_json(&t.to_json()).unwrap(), t, "{name}");
        }
        let mut t = Theme::from_json(r##"{"colors":{"background":"#000000","foreground":"#ffffff"},"shape":{"radius":900},"game":{"hud":"x"}}"##).unwrap();
        assert_eq!((t.radius, t.accent, t.border), (32.0, t.fg, 2.0));
        t.opacity = 0.55;
        let s = t.to_json();
        assert!(s.contains("\"hud\": \"x\"") && s.contains("\"opacity\": 0.55"), "{s}");
        for bad in ["", "{}", r#"{"colors":{"background":"red","foreground":"blue"}}"#, r#"{"colors":[1]}"#] {
            assert!(Theme::from_json(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn icons_lose_their_own_colour_and_gain_the_theme() {
        let mut t = Theme::default();
        // Same brightness, different hue: identical once themed.
        t.icon_style = IconStyle::Accent;
        let icon = |t: &Theme, c: Rgb| t.icon(c, c.luma());
        // Same brightness, different hue: identical once themed.
        assert_eq!(t.icon(Rgb(200, 30, 30), 0.4), t.icon(Rgb(30, 200, 30), 0.4));
        assert!(icon(&t, Rgb(0, 0, 0)).luma() < icon(&t, Rgb(128, 128, 128)).luma());
        assert!(icon(&t, Rgb(128, 128, 128)).luma() < icon(&t, Rgb(255, 255, 255)).luma());
        // With the palette, red stays closest to the theme's red.
        // Its own colour stays that colour, and can be seen.
        for own in [Rgb(20, 20, 120), Rgb(230, 40, 40), Rgb(255, 230, 0), Rgb(0, 60, 20)] {
            for theme in [t.clone(), Theme { bg: Rgb(250, 250, 250), fg: Rgb(20, 20, 20), ..t.clone() }] {
                let c = theme.own_tint(Some(own));
                assert!(apart(c, own) < 4.0 && (c.luma() - theme.bg.luma()).abs() > 0.3, "{own:?} {c:?}");
            }
        }
        assert_eq!((t.own_tint(None), t.own_tint(Some(Rgb(90, 90, 92)))), (t.fg, t.fg));
        t.icon_style = IconStyle::Palette;
        let red = t.icon(Rgb(230, 30, 40), 0.5);
        assert!(red.0 > red.1 + 60 && red.0 > red.2 + 60, "{red:?}");
        let green = t.icon(Rgb(30, 200, 60), 0.5);
        assert!(green.1 > green.0 && green.1 > green.2, "{green:?}");
        assert_eq!(t.icon(Rgb(128, 128, 128), 0.5), t.icon_tint);
        t.icon_strength = 0.0;
        assert_eq!(icon(&t, Rgb(1, 200, 3)), Rgb(1, 200, 3));
    }

    #[test]
    #[cfg(windows)]
    fn switching_carries_over_the_old_choice_and_is_noticed_live() {
        let dir = std::env::temp_dir().join(format!("theme-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("omarchy/themes/mine")).unwrap();
        fs::create_dir_all(dir.join("omarchy/current/theme")).unwrap();
        fs::write(dir.join("omarchy/themes/mine/colors.toml"), "background = \"#010203\" # dark\nforeground = '#ffffff'").unwrap();
        fs::write(dir.join("omarchy/current/theme.name"), "mine\n").unwrap();
        let s = Store::at(&dir);
        s.seed().unwrap();
        let mut live = Live::start(s.clone());
        assert_eq!((live.theme.name.as_str(), live.theme.bg), ("mine", Rgb(1, 2, 3)));
        assert!(s.list().contains(&"mine".into()) && s.set("../x").is_err());
        s.set("nord").unwrap();
        let start = Instant::now();
        while !live.poll() {
            assert!(start.elapsed().as_secs() < 5);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(live.theme.name, "nord");
        assert!(fs::read_to_string(dir.join("omarchy/current/theme/colors.toml")).unwrap().contains("#2e3440"));
        let _ = fs::remove_dir_all(&dir);
    }
}
