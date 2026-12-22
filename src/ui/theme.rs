//! Visual theme and font setup for the UI layer.

use egui::{
    Color32, Context, FontData, FontFamily, FontId, FontInsert, FontPriority, InsertFontFamily,
};

use crate::{config::Config, term::Rgb};

pub const BG: Color32 = Color32::from_rgb(0x1a, 0x1c, 0x20);
pub const FG: Color32 = Color32::from_rgb(0xd8, 0xde, 0xe9);
pub const DIM_FG: Color32 = Color32::from_rgb(0x9a, 0xa2, 0xb0);
pub const TAB_BAR_BG: Color32 = Color32::from_rgb(0x12, 0x13, 0x16);
pub const TAB_ACTIVE_BG: Color32 = Color32::from_rgb(0x2a, 0x2e, 0x36);
pub const TAB_INACTIVE_BG: Color32 = Color32::from_rgb(0x17, 0x19, 0x1c);
pub const TAB_HOVER_BG: Color32 = Color32::from_rgb(0x20, 0x23, 0x28);
pub const ACCENT: Color32 = Color32::from_rgb(0x7a, 0xa2, 0xf7);
pub const MUTED: Color32 = Color32::from_rgb(0x6b, 0x72, 0x80);
pub const ERROR: Color32 = Color32::from_rgb(0xe0, 0x6c, 0x75);

/// Candidate Thai-capable fonts found on common Linux distributions.
const THAI_FALLBACKS: &[&str] = &[
    "/usr/share/fonts/truetype/noto/NotoSansThai-Regular.ttf",
    "/usr/share/fonts/noto/NotoSansThai-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSansThai-Regular.ttf",
    "/usr/share/fonts/TTF/NotoSansThai-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansThaiUI-Regular.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansThai-Regular.otf",
    "/usr/share/fonts/truetype/tlwg/Waree.ttf",
    "/usr/share/fonts/truetype/tlwg/Loma.ttf",
    "/usr/share/fonts/truetype/tlwg/Garuda.ttf",
    "/usr/share/fonts/truetype/tlwg/Kinnari.ttf",
    "/usr/share/fonts/truetype/thai/Garuda.ttf",
];

pub fn rgb(color: Rgb) -> Color32 {
    Color32::from_rgb(color.r, color.g, color.b)
}

/// Install the user font and a best-effort Thai fallback.
pub fn install_fonts(ctx: &Context, config: &Config) {
    if let Some(path) = &config.font_path
        && let Ok(bytes) = std::fs::read(path)
    {
        ctx.add_font(FontInsert::new(
            "user-font",
            FontData::from_owned(bytes),
            vec![InsertFontFamily {
                family: FontFamily::Monospace,
                priority: FontPriority::Highest,
            }],
        ));
    }

    for path in THAI_FALLBACKS {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        ctx.add_font(FontInsert::new(
            "thai-fallback",
            FontData::from_owned(bytes),
            vec![
                InsertFontFamily {
                    family: FontFamily::Proportional,
                    priority: FontPriority::Lowest,
                },
                InsertFontFamily {
                    family: FontFamily::Monospace,
                    priority: FontPriority::Lowest,
                },
            ],
        ));
        break;
    }
}

/// Dark theme matching the terminal palette.
pub fn apply_visuals(ctx: &Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = BG;
    visuals.override_text_color = Some(FG);
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.4);
    ctx.set_visuals(visuals);
}

/// Size of one terminal cell (width, height) for the given font size.
pub fn cell_size(ctx: &Context, font_size: f32) -> (f32, f32) {
    let font_id = FontId::monospace(font_size);
    ctx.fonts_mut(|fonts| {
        (
            fonts.glyph_width(&font_id, 'm').max(1.0),
            fonts.row_height(&font_id).ceil().max(1.0),
        )
    })
}
