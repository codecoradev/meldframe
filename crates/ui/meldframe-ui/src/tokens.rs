//! The one place for colour, font-size and duration literals (U4): the token table of `DESIGN.md` section 12 as Rust.
//!
//! Every UI crate of every front end reads its values from here (the Rune views through `meldframe-ui-rune`); `cargo xtask
//! ui-literals` rejects a literal anywhere else. The table has no dependency and builds for every target. The test
//! `tests/design_file.rs` fails when this file and the token block of `DESIGN.md` differ, so the web tokens
//! (`packages/web-tokens`, held equal to the same block) and these agree. Sizes are in points (the px of the web), durations
//! in milliseconds, and a colour is `#rrggbb` text (an effect may be `rgba(...)` or a shadow).

/// The two appearances.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Theme {
    Dark,
    Light,
}

impl Theme {
    pub const ALL: [Theme; 2] = [Theme::Dark, Theme::Light];

    /// The word `DESIGN.md` and the web tokens call it by.
    pub const fn name(self) -> &'static str {
        match self {
            Theme::Dark => "dark",
            Theme::Light => "light",
        }
    }
}

/// A table of roles with a value for each theme: an enum of the roles, their names and their values.
macro_rules! roles {
    ($(#[$meta:meta])* $enum:ident { $($variant:ident $name:literal $dark:literal $light:literal;)* }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $enum {
            $($variant),*
        }

        impl $enum {
            /// Every role, in the order of the table.
            pub const ALL: &'static [$enum] = &[$($enum::$variant),*];

            /// The role's name in `DESIGN.md` (`colour.dark.<name>`).
            pub const fn name(self) -> &'static str {
                match self {
                    $($enum::$variant => $name),*
                }
            }

            /// The value in `theme`.
            pub const fn value(self, theme: Theme) -> &'static str {
                match (self, theme) {
                    $(($enum::$variant, Theme::Dark) => $dark, ($enum::$variant, Theme::Light) => $light),*
                }
            }
        }
    };
}

roles! {
    /// A colour role that is a plain `#rrggbb` in both themes.
    Colour {
    Canvas "canvas" "#161618" "#e9e9ec";
    Sidebar "sidebar" "#1b1b1e" "#f4f4f5";
    Surface "surface" "#1e1e21" "#ffffff";
    SurfaceRaised "surface-raised" "#26262b" "#ffffff";
    Field "field" "#26262a" "#f4f4f5";
    Control "control" "#2e2e34" "#ececef";
    ControlSelected "control-selected" "#3a3a40" "#e4e4e7";
    MenuBorder "menu-border" "#3a3a42" "#d4d4d8";
    Divider "divider" "#34343a" "#d4d4d8";
    Border "border" "#2e2e33" "#e4e4e7";
    BorderStrong "border-strong" "#4a4a52" "#a1a1aa";
    Hairline "hairline" "#2a2a2e" "#ececef";
    Text "text" "#e4e4e7" "#18181b";
    TextStrong "text-strong" "#f4f4f5" "#09090b";
    TextMuted "text-muted" "#a1a1aa" "#52525b";
    TextSecondary "text-secondary" "#d4d4d8" "#27272a";
    TextFaint "text-faint" "#52525b" "#a1a1aa";
    IconMuted "icon-muted" "#71717a" "#71717a";
    Accent "accent" "#3b82f6" "#2563eb";
    AccentStrong "accent-strong" "#2563eb" "#2563eb";
    AccentHover "accent-hover" "#1d4ed8" "#1d4ed8";
    AccentPressed "accent-pressed" "#1e40af" "#1e40af";
    OnAccent "on-accent" "#ffffff" "#ffffff";
    Selection "selection" "#60a5fa" "#2563eb";
    SelectionText "selection-text" "#bfdbfe" "#1e40af";
    ChipBg "chip-bg" "#1f2540" "#e0e7ff";
    ChipBorder "chip-border" "#343d6e" "#a5b4fc";
    ChipText "chip-text" "#c7d2fe" "#3730a3";
    Person "person" "#6e60ea" "#5b4bd6";
    Agent1 "agent-1" "#fb923c" "#c2410c";
    Agent2 "agent-2" "#2dd4bf" "#0e7490";
    Agent3 "agent-3" "#c084fc" "#7e22ce";
    OnAgent "on-agent" "#1c1917" "#ffffff";
    Success "success" "#4ade80" "#15803d";
    Warning "warning" "#fde68a" "#92400e";
    WarningBg "warning-bg" "#26221a" "#fffbeb";
    Danger "danger" "#f87171" "#b91c1c";
    DangerBg "danger-bg" "#2a1f1f" "#fef2f2";
    DangerText "danger-text" "#fca5a5" "#991b1b";
    DangerStrong "danger-strong" "#b91c1c" "#b91c1c";
    DangerHover "danger-hover" "#991b1b" "#991b1b";
    DangerPressed "danger-pressed" "#7f1d1d" "#7f1d1d";
    Info "info" "#93c5fd" "#1d4ed8";
    ReviewBg "review-bg" "#2b2118" "#ffedd5";
    ReviewText "review-text" "#fdba74" "#9a3412";
    }
}

roles! {
    /// A role that is translucent or a shadow in at least one theme: `rgba(r,g,b,a)`, `#rrggbb` or
    /// `<x> <y> <blur> rgba(...)`.
    Effect {
    DiffAdd "diff-add" "rgba(74,222,128,0.10)" "rgba(21,128,61,0.10)";
    DiffDelete "diff-delete" "rgba(248,113,113,0.10)" "rgba(185,28,28,0.10)";
    SelectionBg "selection-bg" "rgba(96,165,250,0.18)" "#dbeafe";
    Scrim "scrim" "rgba(0,0,0,0.5)" "rgba(0,0,0,0.35)";
    ShadowFloat "shadow-float" "0 8px 24px rgba(0,0,0,0.35)" "0 8px 24px rgba(24,24,27,0.12)";
    ShadowPopover "shadow-popover" "0 12px 32px rgba(0,0,0,0.5)" "0 12px 32px rgba(24,24,27,0.18)";
    ShadowDialog "shadow-dialog" "0 24px 64px rgba(0,0,0,0.6)" "0 24px 64px rgba(24,24,27,0.22)";
    }
}

/// A scale of numbers: a module of constants and the table of their `DESIGN.md` names (`<group>.<name>`).
macro_rules! scale {
    ($module:ident $group:literal { $($konst:ident $name:literal $value:literal;)* }) => {
        #[doc = concat!("The `", $group, "` tokens.")]
        pub mod $module {
            $(pub const $konst: f32 = $value;)*
            /// The group's name in `DESIGN.md`.
            pub const GROUP: &str = $group;
            /// Every token of the group as its name and value.
            pub const ALL: &[(&str, f32)] = &[$(($name, $value)),*];
        }
    };
}

scale! { font_size "font-size" {
    CAPTION "caption" 11.0;
    SMALL "small" 12.0;
    BODY "body" 13.0;
    TITLE "title" 16.0;
    HEADING "heading" 22.0;
    DISPLAY "display" 24.0;
} }

scale! { font_weight "font-weight" {
    REGULAR "regular" 400.0;
    MEDIUM "medium" 500.0;
    SEMIBOLD "semibold" 600.0;
    BOLD "bold" 700.0;
} }

scale! { line_height "line-height" {
    TIGHT "tight" 1.2;
    BODY "body" 1.45;
    RELAXED "relaxed" 1.5;
} }

scale! { space "space" {
    S1 "1" 4.0;
    S2 "2" 8.0;
    S3 "3" 12.0;
    S4 "4" 16.0;
    S5 "5" 24.0;
    S6 "6" 32.0;
} }

scale! { radius "radius" {
    XS "xs" 4.0;
    SM "sm" 6.0;
    MD "md" 8.0;
    LG "lg" 12.0;
    PILL "pill" 999.0;
} }

scale! { size "size" {
    CONTROL_SM "control-sm" 24.0;
    CONTROL_MD "control-md" 28.0;
    CONTROL_LG "control-lg" 32.0;
    CONTROL_WIDE "control-wide" 34.0;
    CONTROL_XL "control-xl" 36.0;
    SIDEBAR "sidebar" 248.0;
    LAYERS "layers" 260.0;
    INSPECTOR "inspector" 288.0;
    ACTIVITY "activity" 360.0;
    CHAT "chat" 352.0;
    FILES "files" 280.0;
    TOP_CARD "top-card" 52.0;
    VARIABLES_LIST "variables-list" 192.0;
} }

scale! { stroke "stroke" {
    SELECTION "selection" 1.5;
    ICON "icon" 1.5;
    FOCUS "focus" 2.0;
    FOCUS_OFFSET "focus-offset" 2.0;
} }

scale! { opacity "opacity" {
    DISABLED "disabled" 0.5;
} }

scale! { duration "duration" {
    FAST "fast" 120.0;
    BASE "base" 200.0;
    SLOW "slow" 320.0;
    TOUCH_RING "touch-ring" 1500.0;
    REDUCED_MOTION_HOLD "reduced-motion-hold" 2000.0;
    NOTICE "notice" 6000.0;
} }

/// The sans font stack of `DESIGN.md` (`font-family.sans`).
pub const FONT_FAMILY_SANS: &str = "Inter, system-ui, sans-serif";
/// The mono font stack of `DESIGN.md` (`font-family.mono`).
pub const FONT_FAMILY_MONO: &str = "JetBrains Mono, ui-monospace, monospace";
/// The curve of every transition (`easing.standard`).
pub const EASING_STANDARD: &str = "cubic-bezier(0.2, 0, 0, 1)";

/// Every token as `(key, value)` with the keys of `DESIGN.md` (`colour.dark.canvas`, `font-size.body`, ...), the text the
/// test compares with the token block of the design file.
pub fn all() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for theme in Theme::ALL {
        let t = theme.name();
        out.extend(Colour::ALL.iter().map(|c| {
            (
                format!("colour.{t}.{}", c.name()),
                c.value(theme).to_owned(),
            )
        }));
        out.extend(Effect::ALL.iter().map(|e| {
            (
                format!("colour.{t}.{}", e.name()),
                e.value(theme).to_owned(),
            )
        }));
    }
    out.push(("font-family.sans".to_owned(), FONT_FAMILY_SANS.to_owned()));
    out.push(("font-family.mono".to_owned(), FONT_FAMILY_MONO.to_owned()));
    for (group, items) in GROUPS {
        out.extend(
            items
                .iter()
                .map(|(n, v)| (format!("{group}.{n}"), v.to_string())),
        );
    }
    out.push(("easing.standard".to_owned(), EASING_STANDARD.to_owned()));
    out
}

/// The scales by group name.
const GROUPS: &[(&str, &[(&str, f32)])] = &[
    (font_size::GROUP, font_size::ALL),
    (font_weight::GROUP, font_weight::ALL),
    (line_height::GROUP, line_height::ALL),
    (space::GROUP, space::ALL),
    (radius::GROUP, radius::ALL),
    (size::GROUP, size::ALL),
    (stroke::GROUP, stroke::ALL),
    (opacity::GROUP, opacity::ALL),
    (duration::GROUP, duration::ALL),
];
