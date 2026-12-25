use egui::{Color32, FontId, Margin, Rounding, Stroke, TextStyle, Visuals};

/// Clean, airy light-mode Bento design system inspired by the user's UI reference.
/// Soft #F4F5F7 canvas, pure #FFFFFF floating cards, crisp #111827 typography,
/// fresh lime-green (#7AC733) status/progress accents, and solid charcoal CTA buttons.
pub struct Palette;

impl Palette {
    // Surfaces
    pub const CANVAS: Color32 = Color32::from_rgb(244, 245, 247); // #F4F5F7
    pub const SURFACE: Color32 = Color32::from_rgb(255, 255, 255); // #FFFFFF
    pub const SURFACE_SUBTLE: Color32 = Color32::from_rgb(248, 249, 251); // #F8F9FB
    pub const PILL_BG: Color32 = Color32::from_rgb(243, 244, 246); // #F3F4F6
    pub const BORDER: Color32 = Color32::from_rgb(232, 234, 238); // #E8EAEE
    pub const BORDER_STRONG: Color32 = Color32::from_rgb(209, 213, 219); // #D1D5DB

    // Typography
    pub const INK: Color32 = Color32::from_rgb(17, 24, 39); // #111827
    pub const INK_SECONDARY: Color32 = Color32::from_rgb(107, 114, 128); // #6B7280
    pub const INK_MUTED: Color32 = Color32::from_rgb(156, 163, 175); // #9CA3AF

    // Signature Accents (matching reference lime-green + warm amber + solid charcoal CTA)
    pub const LIME: Color32 = Color32::from_rgb(122, 199, 51); // #7AC733
    pub const LIME_DARK: Color32 = Color32::from_rgb(77, 148, 26); // #4D941A
    pub const LIME_SOFT: Color32 = Color32::from_rgb(236, 248, 224); // #ECF8E0
    pub const AMBER: Color32 = Color32::from_rgb(245, 158, 11); // #F59E0B
    pub const AMBER_SOFT: Color32 = Color32::from_rgb(254, 243, 199); // #FEF3C7
    pub const AMBER_TEXT: Color32 = Color32::from_rgb(180, 83, 9); // #B45309
    pub const DESTRUCTIVE: Color32 = Color32::from_rgb(220, 38, 38); // #DC2626

    // Category Vector Icon Colors (refined, high-contrast on white)
    pub const FOLDER: Color32 = Color32::from_rgb(234, 154, 20);
    pub const IMAGE: Color32 = Color32::from_rgb(14, 165, 233);
    pub const VIDEO: Color32 = Color32::from_rgb(139, 92, 246);
    pub const AUDIO: Color32 = Color32::from_rgb(236, 72, 153);
    pub const DOC: Color32 = Color32::from_rgb(13, 148, 136);
    pub const CODE: Color32 = Color32::from_rgb(77, 148, 26);
    pub const ARCHIVE: Color32 = Color32::from_rgb(234, 88, 12);
}

pub fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();

    style.text_styles = [
        (TextStyle::Heading, FontId::proportional(17.5)),
        (TextStyle::Body, FontId::proportional(13.0)),
        (TextStyle::Button, FontId::proportional(12.5)),
        (TextStyle::Small, FontId::proportional(11.5)),
        (TextStyle::Monospace, FontId::monospace(11.8)),
    ]
    .into();

    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.window_margin = Margin::same(14.0);
    style.spacing.scroll.bar_width = 7.0;
    // Prevent I-beam text-selection cursor on sidebar items, headers, and cards!
    style.interaction.selectable_labels = false;

    let mut visuals = Visuals::light();
    visuals.panel_fill = Palette::CANVAS;
    visuals.window_fill = Palette::SURFACE;
    visuals.extreme_bg_color = Palette::SURFACE;
    visuals.faint_bg_color = Palette::SURFACE_SUBTLE;
    visuals.code_bg_color = Palette::SURFACE_SUBTLE;

    visuals.override_text_color = Some(Palette::INK);
    visuals.hyperlink_color = Palette::LIME_DARK;
    visuals.selection.bg_fill = Palette::LIME_SOFT;
    visuals.selection.stroke = Stroke::new(1.0_f32, Palette::LIME);

    visuals.window_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    visuals.window_rounding = Rounding::same(14.0);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: egui::vec2(0.0, 6.0),
        blur: 18.0,
        spread: 0.0,
        color: Color32::from_black_alpha(18),
    };

    visuals.widgets.noninteractive.bg_fill = Palette::SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = Palette::SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Palette::INK_SECONDARY);
    visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

    visuals.widgets.inactive.bg_fill = Palette::SURFACE;
    visuals.widgets.inactive.weak_bg_fill = Palette::SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Palette::INK);
    visuals.widgets.inactive.rounding = Rounding::same(8.0);

    visuals.widgets.hovered.bg_fill = Palette::PILL_BG;
    visuals.widgets.hovered.weak_bg_fill = Palette::PILL_BG;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Palette::BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, Palette::INK);
    visuals.widgets.hovered.rounding = Rounding::same(8.0);

    visuals.widgets.active.bg_fill = Palette::INK;
    visuals.widgets.active.weak_bg_fill = Palette::INK;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, Palette::INK);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, Palette::SURFACE);
    visuals.widgets.active.rounding = Rounding::same(8.0);

    style.visuals = visuals;
    ctx.set_style(style);
}
