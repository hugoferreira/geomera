use crate::icons::Icon;
use eframe::egui::{self, Align2, FontId, Rect, Stroke, StrokeKind, Ui, Vec2};
use egui_pop_core::theme::{self, ThemeSpec, Tokens};
use geomera::ConstraintKind;

const TOOLBAR: &[(Icon, &str)] = &[
    (Icon::Brand, "Brand"),
    (Icon::Copy, "Copy to clipboard"),
    (Icon::Save, "Save"),
    (Icon::ZoomOut, "Zoom out"),
    (Icon::ZoomIn, "Zoom in"),
    (Icon::Fit, "Fit"),
    (Icon::GridLines, "Grid lines"),
    (Icon::GridPoints, "Grid points"),
    (Icon::GridOff, "Grid off"),
    (Icon::Constraints, "Constraints"),
];

pub(super) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([950.0, 790.0])
            .with_min_inner_size([530.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Geomera Icon Study",
        options,
        Box::new(|creation| {
            creation.egui_ctx.set_theme(egui::Theme::Dark);
            theme::install(&creation.egui_ctx, &ThemeSpec::new("one-dark-pro"));
            Ok(Box::new(IconStudy))
        }),
    )?;
    Ok(())
}

struct IconStudy;

impl eframe::App for IconStudy {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let tokens = Tokens::of(ui.ctx());
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.heading("Geomera icon study");
            ui.label("Production glyphs at 18 and 36 logical points on the One Dark surfaces.");
            ui.add_space(12.0);
            ui.heading("Toolbar");
            study_toolbar(ui, &tokens);
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                for &(icon, name) in TOOLBAR {
                    specimen(ui, &tokens, icon, name, false);
                }
            });
            ui.add_space(12.0);
            ui.heading("Constraint markers");
            ui.horizontal_wrapped(|ui| {
                for &kind in ConstraintKind::ALL {
                    specimen(ui, &tokens, Icon::Constraint(kind), kind.label(), true);
                }
            });
        });
    }
}

fn study_toolbar(ui: &mut Ui, tokens: &Tokens) {
    egui::Frame::new()
        .fill(tokens.surface.panel)
        .inner_margin(egui::Margin::symmetric(10, 8))
        .corner_radius(tokens.radius.widget)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("Solution 1 / 4");
                for (icon, label, selected) in [
                    (Icon::Constraints, "Constraints", true),
                    (Icon::GridLines, "Grid: Lines", false),
                    (Icon::ZoomOut, "Zoom out", false),
                ] {
                    let _ = icon.button(ui, tokens, label, true, selected);
                }
                ui.monospace("100%");
                for (icon, label) in [(Icon::ZoomIn, "Zoom in"), (Icon::Fit, "Fit sketch to view")]
                {
                    let _ = icon.button(ui, tokens, label, true, false);
                }
                ui.separator();
                let _ = Icon::Copy.button(ui, tokens, "Copy sketch source or drawing", true, false);
                let _ = Icon::Save.button(ui, tokens, "Save (disabled)", false, false);
            });
        });
}

fn specimen(ui: &mut Ui, tokens: &Tokens, icon: Icon, name: &str, marker: bool) {
    const CELL: f32 = 126.0;
    let (response, painter) = ui.allocate_painter(Vec2::new(CELL, 69.0), egui::Sense::hover());
    let bounds = response.rect.shrink(3.0);
    painter.rect_filled(bounds, tokens.radius.widget, tokens.surface.sunken);
    for (index, size) in [Icon::TOOL_SIZE, Icon::TOOL_SIZE * 2.0]
        .into_iter()
        .enumerate()
    {
        let center = bounds.center_top() + Vec2::new(if index == 0 { -28.0 } else { 25.0 }, 23.0);
        let grid = Rect::from_center_size(center, Vec2::splat(size + 5.0));
        painter.rect_stroke(
            grid,
            tokens.radius.widget,
            Stroke::new(1.0, tokens.border.default),
            StrokeKind::Inside,
        );
        icon.paint(
            &painter,
            Rect::from_center_size(center, Vec2::splat(size)),
            if marker || matches!(icon, Icon::Brand) {
                tokens.accent.default
            } else {
                tokens.text.strong
            },
        );
    }
    painter.text(
        bounds.center_bottom() - Vec2::new(0.0, 4.0),
        Align2::CENTER_BOTTOM,
        name,
        FontId::proportional(11.0),
        tokens.text.muted,
    );
}
