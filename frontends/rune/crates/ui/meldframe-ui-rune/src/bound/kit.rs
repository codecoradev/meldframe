//! The token table as a `rune_kit::Kit`: the semantic tokens the components of the kit read (E8.3.1). `kit(theme)` fills the whole
//! palette, the elevation, the type scale, the radii, the motion, and the size and look of the buttons, icon buttons, switches and
//! fields from the table. What it leaves as the kit's neutral defaults is what no control of this crate reads: the glyphs (the
//! kit's icons), `blend_over`, `ring`, `forced` and the metrics of the other components (segmented, dialog, menu, popover,
//! checkbox and the rest), which the slices that build those controls set.
//!
//! A control that needs another fill than the shared one (a primary button, a field in error) takes a copy of the kit with that
//! role changed in `controls`, never a colour of its own.

use super::{
    Colour as C, Effect, Theme, colour, duration, effect, font_size, font_weight, radius, scale,
    shadow, size, space, stroke,
};
use rune::{Color, Shadow, Spring};
use rune_kit::{
    ButtonMetrics, BySize, ControlSize, Elevation, FieldMetrics, IconButtonMetrics, Kit, Metrics,
    Motion, Palette, Radius, StateColors, SwitchLook, SwitchMetrics, Type,
};
use std::cell::RefCell;
use std::rc::Rc;

/// The width of a hairline outline: a field's and a switch's edge. DESIGN.md 5.1 draws them 1 px, and the stroke scale of the
/// table (selection 1.5, icon 1.5, focus 2) has no hairline, so this is the one width here that is not a token.
pub const HAIRLINE: f32 = 1.0;

/// The kit of `theme`.
pub fn kit(theme: Theme) -> Kit {
    let mut k = Kit::neutral(theme == Theme::Dark);
    k.c = palette(theme);
    k.elevation = elevation(theme);
    k.ty = type_scale();
    k.radius = Radius {
        xs: radius::XS,
        sm: radius::SM,
        md: radius::MD,
        lg: radius::LG,
        xl: radius::LG,
    };
    k.motion = Motion {
        control: spring(duration::FAST),
        overlay: spring(duration::BASE),
        disclosure: spring(duration::SLOW),
    };
    // An invalid field paints its text in the danger colour, as the web's does.
    k.invalid_text = true;
    k.metrics = metrics(theme, &k);
    k
}

thread_local! {
    /// The kit of each theme, built the first time a view asks for it: the table is constant, so it never goes stale.
    static KITS: RefCell<[Option<Rc<Kit>>; 2]> = const { RefCell::new([None, None]) };
}

/// The kit of `theme`, built once on this thread and handed out again: a view that called `kit` on every frame would parse about
/// ninety colours each time. Controls borrow it (`build(&shared)`).
pub fn shared_kit(theme: Theme) -> Rc<Kit> {
    let at = usize::from(theme == Theme::Light);
    KITS.with(|kits| {
        kits.borrow_mut()[at]
            .get_or_insert_with(|| Rc::new(kit(theme)))
            .clone()
    })
}

/// A critically damped spring that settles in about `ms` milliseconds.
fn spring(ms: f32) -> Spring {
    Spring::new(ms / 1000.0, 0.0)
}

fn palette(t: Theme) -> Palette {
    let c = |role: C| colour(t, role);
    let none = Color::TRANSPARENT;
    let status = |bg: C, fg: C, border: C, icon: C| StateColors {
        bg: c(bg),
        fg: c(fg),
        border: c(border),
        icon: c(icon),
    };
    Palette {
        page: c(C::Canvas),
        bg_base: c(C::Surface),
        bg_deep: c(C::Canvas),
        layer_01: c(C::Sidebar),
        layer_02: c(C::Field),
        layer_03: c(C::Control),
        layer_04: c(C::Control),
        bg_inverse: c(C::Text),
        bg_contrast: c(C::Text),
        bg_button_neutral: c(C::Control),
        bg_icon_button_contrast: c(C::Text),
        bg_accent: c(C::AccentStrong),
        submit_highlight: none,
        submit_hover: c(C::AccentHover),
        submit_fg: c(C::OnAccent),
        submit_icon: c(C::OnAccent),
        text_base: c(C::Text),
        text_muted: c(C::TextMuted),
        text_faint: c(C::TextFaint),
        text_inverse: c(C::Surface),
        text_contrast: c(C::Surface),
        text_accent: c(C::Selection),
        icon_base: c(C::Text),
        icon_muted: c(C::IconMuted),
        icon_faint: c(C::TextFaint),
        icon_inverse: c(C::Surface),
        icon_contrast: c(C::Surface),
        icon_accent: c(C::Selection),
        border_muted: c(C::Hairline),
        border_base: c(C::Border),
        border_strong: c(C::BorderStrong),
        border_focus: c(C::Selection),
        hover: c(C::ControlSelected),
        pressed: c(C::Field),
        contrast_hover: c(C::AccentHover),
        contrast_pressed: c(C::AccentPressed),
        scrim: effect(t, Effect::Scrim),
        depth_top: none,
        depth_bottom: none,
        white: c(C::OnAccent),
        black: c(C::Canvas),
        knob: c(C::TextMuted),
        knob_on: c(C::OnAccent),
        success: status(C::Surface, C::Success, C::Success, C::Success),
        warning: status(C::WarningBg, C::Warning, C::Warning, C::Warning),
        danger: status(C::DangerBg, C::DangerText, C::Danger, C::Danger),
        info: status(C::ChipBg, C::Info, C::ChipBorder, C::Info),
        surface_base: c(C::Field),
        surface_weak: c(C::Sidebar),
        surface_hover: c(C::Control),
        surface_raised: c(C::SurfaceRaised),
        surface_raised_base: c(C::SurfaceRaised),
        surface_raised_hover: c(C::Control),
        surface_float: c(C::SurfaceRaised),
        surface_disabled: c(C::Field),
        border_weak: c(C::Divider),
        border_hover: c(C::BorderStrong),
        border_active: c(C::Selection),
        border_disabled: c(C::Divider),
        text_strong: c(C::TextStrong),
        text_weak: c(C::TextMuted),
        text_invert_strong: c(C::Surface),
        icon_weaker: c(C::TextFaint),
        std_border: c(C::BorderStrong),
        std_icon: c(C::IconMuted),
        std_icon_invert: c(C::OnAccent),
        std_icon_strong: c(C::Text),
        std_text: c(C::TextSecondary),
    }
}

/// Nothing casts a shadow but a floating panel, a popover and a dialog (DESIGN.md 6); a field's outline is a ring of the divider
/// colour, a hairline wide (the same ring a text input draws for its edge).
fn elevation(t: Theme) -> Elevation {
    let layer = |role| shadow(t, role).into_iter().collect::<Vec<_>>();
    let edge = Shadow {
        spread: HAIRLINE,
        color: colour(t, C::Divider),
        ..Shadow::default()
    };
    let mut e = Elevation::default().with_input([edge]);
    e.floating = layer(Effect::ShadowFloat);
    e.overlay = layer(Effect::ShadowDialog);
    e.md = layer(Effect::ShadowPopover);
    e
}

fn type_scale() -> Type {
    let (regular, medium) = (font_weight::REGULAR, font_weight::MEDIUM);
    let style = |size, weight| scale::text_style(size, weight);
    Type {
        ui: style(font_size::BODY, regular),
        ui_medium: scale::label(),
        ui_compact: style(font_size::SMALL, regular),
        small: style(font_size::CAPTION, regular),
        small_medium: style(font_size::CAPTION, medium),
        body: style(font_size::BODY, regular),
        body_medium: style(font_size::BODY, medium),
        text_small: style(font_size::SMALL, regular),
        text_small_medium: scale::label(),
        text_xsmall: style(font_size::CAPTION, regular),
        text_xsmall_medium: style(font_size::CAPTION, medium),
        mono: scale::mono(),
    }
}

/// One value for each of the five sizes of the kit.
fn table<T>(f: impl Fn(ControlSize) -> T) -> BySize<T> {
    BySize {
        mini: f(ControlSize::Mini),
        small: f(ControlSize::Small),
        regular: f(ControlSize::Regular),
        large: f(ControlSize::Large),
        extra_large: f(ControlSize::ExtraLarge),
    }
}

/// The sizes of the controls. A text button is 28 (`Regular`), 32 (`Large`) or 34 high (`ExtraLarge`): the kit sets its text in 9 and
/// 11 points at `Mini` and `Small`, which no control of ours uses, so those two hold the smallest hit area and are not exposed. An
/// icon button is 24, 28, 32 or 36 square.
fn metrics(t: Theme, k: &Kit) -> Metrics {
    let by = |mini, small, regular, large, extra_large| BySize {
        mini,
        small,
        regular,
        large,
        extra_large,
    };
    let heights = by(
        size::CONTROL_SM,
        size::CONTROL_SM,
        size::CONTROL_MD,
        size::CONTROL_LG,
        size::CONTROL_WIDE,
    );
    let squares = by(
        size::CONTROL_SM,
        size::CONTROL_MD,
        size::CONTROL_LG,
        size::CONTROL_XL,
        size::CONTROL_XL,
    );
    let padding = by(space::S3, space::S3, space::S3, space::S4, space::S4);
    let glyph = space::S4;
    let button = |i: ControlSize| ButtonMetrics {
        height: heights.get(i),
        padding_x: padding.get(i),
        radius: radius::MD,
        icon: glyph,
    };
    let square = |i: ControlSize| IconButtonMetrics {
        size: squares.get(i),
        radius: radius::MD,
        icon: glyph,
    };
    // A track one control height wide and a step of space high, a round thumb in it a hair from the edge.
    let switch = |_: ControlSize| SwitchMetrics {
        track_width: size::CONTROL_LG,
        track_height: space::S4,
        knob_width: space::S3,
        knob_height: space::S3,
        inset: space::S1 / 2.0,
    };
    Metrics {
        button: Some(table(button)),
        icon_button: Some(table(square)),
        switch: Some(table(switch)),
        switch_look: Some(SwitchLook {
            track_border: HAIRLINE,
            track_border_off: colour(t, C::BorderStrong),
            track_border_on: colour(t, C::AccentStrong),
            ..SwitchLook::flat(k)
        }),
        field: Some(FieldMetrics {
            height: size::CONTROL_LG,
            large_height: size::CONTROL_WIDE,
            padding_x: space::S3,
            radius: radius::MD,
            focus_width: stroke::FOCUS,
            focus_offset: stroke::FOCUS_OFFSET,
        }),
        ..Metrics::default()
    }
}
