mod colors;

use crate::app_state::{AppState, ShapeFillMode, Tool, ToolWithLabels};
use crate::display::left_panel::colors::ColorControls;
use egui::{Button, ComboBox, Panel, RichText, Ui, vec2};

pub struct LeftPanel {}

impl LeftPanel {
    /// Draws the left-hand side panel containing basic tool/color indicators.
    pub fn draw(ui: &mut Ui, app_state: &mut AppState) {
        Panel::left("left_panel")
            .exact_size(230.0)
            .resizable(false)
            .show(ui, |ui| {
                Panel::bottom("color_panel")
                    .exact_size(200.0)
                    .resizable(false)
                    .show(ui, |ui| {
                        ColorControls::draw(ui, app_state);
                    });
                Panel::top("tools_panel").resizable(false).show(ui, |ui| {
                    Self::draw_tools(ui, app_state);
                });
            });
    }

    fn draw_tools(ui: &mut Ui, app_state: &mut AppState) {
        ui.add_space(8.0);
        ui.heading("Tools");
        ui.separator();

        let mut selected_tool: Option<&ToolWithLabels> = None;

        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(1.0, 1.0);
            ui.columns(2, |columns| {
                for (index, data) in Tool::iter_with_labels().enumerate() {
                    let ui = &mut columns[index % 2];

                    let response = ui.add(
                        Button::new((data.icon.codepoint, data.short_label))
                            .corner_radius(0.0)
                            .min_size(vec2(ui.available_width(), 32.0))
                            .selected(app_state.selected_tool() == data.tool),
                    );
                    if response.clicked() {
                        app_state.set_selected_tool(data.tool);
                    }
                    response.on_hover_text(data.full_label);

                    // Re-evaluate tool selection after possibly setting this tool as selected.
                    if app_state.selected_tool() == data.tool {
                        selected_tool = Some(data);
                    }
                }
            });
        });

        ui.separator();
        ui.label(
            RichText::new(selected_tool.map_or("No tool selected", |data| data.full_label))
                .size(18.0),
        );

        ui.scope(|ui| {
            ui.visuals_mut().widgets.noninteractive.fg_stroke.color =
                ui.visuals().widgets.inactive.fg_stroke.color;

            if selected_tool.is_some_and(|data| {
                data.tool == Tool::Paintbrush
                    || data.tool == Tool::Eraser
                    || data.tool == Tool::Line
                    || data.tool == Tool::Curve
                    || data.tool == Tool::Rectangle
                    || data.tool == Tool::Ellipse
            }) {
                ui.checkbox(&mut app_state.tool_settings.anti_alias, "Anti-alias");
                ui.horizontal(|ui| {
                    ui.label("Stroke width:");
                    ui.add(
                        egui::DragValue::new(&mut app_state.tool_settings.stroke_width)
                            .range(1..=1000),
                    );
                });
            }

            if selected_tool.is_some_and(|data| data.tool == Tool::PaintBucket) {
                ui.horizontal(|ui| {
                    ui.label("Fill tolerance:");
                    ui.add(
                        egui::DragValue::new(&mut app_state.tool_settings.fill_tolerance)
                            .range(0..=255),
                    );
                });
            }

            if selected_tool
                .is_some_and(|data| data.tool == Tool::Rectangle || data.tool == Tool::Ellipse)
            {
                ui.horizontal(|ui| {
                    let fill_mode = &mut app_state.tool_settings.shape_fill_mode;
                    ui.label("Fill mode:");
                    ComboBox::from_id_salt("Fill mode")
                        .selected_text(format!("{fill_mode:?}"))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(fill_mode, ShapeFillMode::None, "No fill");
                            ui.selectable_value(
                                fill_mode,
                                ShapeFillMode::Background,
                                "Fill with background",
                            );
                            ui.selectable_value(
                                fill_mode,
                                ShapeFillMode::Foreground,
                                "Fill with foreground",
                            );
                        });
                });
            }
        });

        if selected_tool.is_some_and(|data| data.tool == Tool::ColorPicker) {
            ui.label("No settings.");
        }
    }
}
