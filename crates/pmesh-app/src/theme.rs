use egui::epaint::text::{FontData, FontDefinitions};
use egui::{Color32, FontFamily, FontId, TextStyle, Theme};

/// One font, Hack, because its licence is permissive.
pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    fonts.font_data.insert("Hack".into(), FontData::from_static(epaint_default_fonts::HACK_REGULAR).into());
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec!["Hack".into()]);
    }
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|style| {
        for (kind, size) in [
            (TextStyle::Small, 11.0),
            (TextStyle::Body, 12.5),
            (TextStyle::Button, 12.5),
            (TextStyle::Monospace, 12.5),
            (TextStyle::Heading, 14.0),
        ] {
            style.text_styles.insert(kind, FontId::new(size, FontFamily::Proportional));
        }
        style.spacing.button_padding = egui::vec2(8.0, 4.0);
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    });
}

/// Colours of the 3D view.
#[derive(Clone, Copy, PartialEq)]
pub struct Palette {
    pub background: Color32,
    /// Faces without a material.
    pub face: Color32,
    pub edge: Color32,
    pub vertex: Color32,
    pub selected: Color32,
    pub selected_face: Color32,
    pub grid: Color32,
    /// X, Y and Z.
    pub axes: [Color32; 3],
}

pub fn palette(theme: Theme) -> Palette {
    let c = Color32::from_rgb;
    let axes = [c(214, 74, 74), c(82, 165, 82), c(76, 126, 224)];
    match theme {
        Theme::Dark => Palette {
            background: c(38, 41, 46),
            face: c(158, 163, 170),
            edge: c(16, 18, 22),
            vertex: c(8, 9, 11),
            selected: c(255, 150, 30),
            selected_face: c(236, 160, 84),
            grid: c(62, 66, 74),
            axes,
        },
        Theme::Light => Palette {
            background: c(234, 237, 241),
            face: c(186, 191, 198),
            edge: c(44, 50, 60),
            vertex: c(20, 24, 30),
            selected: c(226, 98, 0),
            selected_face: c(250, 176, 104),
            grid: c(205, 211, 220),
            axes,
        },
    }
}

pub fn error(visuals: &egui::Visuals) -> Color32 {
    if visuals.dark_mode { Color32::from_rgb(255, 128, 118) } else { Color32::from_rgb(176, 28, 20) }
}
