use crate::app_state::canvas::canvas_pos::CanvasPos;
use crate::app_state::canvas::staging_layer::DrawableShape;
use crate::app_state::{AppState, MAX_ZOOM, MIN_ZOOM, Tool, ToolSettings};
use crate::display::scrollbar::{
    SCROLLBAR_TRACK_COLOR, SCROLLBAR_TRACK_SIZE_PT, Scrollbar, ScrollbarAxis,
};
use egui::{CentralPanel, Key, Response, Ui, Vec2};
use std::f32::consts::FRAC_PI_4;

pub struct CanvasPanel {
    egui_ctx: egui::Context,
    canvas_view_texture_id: Option<egui::TextureId>,
    scrollbars: CanvasPanelScrollbars,
    tool_settings_on_last_draw: Option<ToolSettings>,
    tool_on_last_draw: Option<Tool>,
}

struct CanvasPanelScrollbars {
    horizontal: Scrollbar,
    vertical: Scrollbar,
}

impl CanvasPanel {
    pub fn new(egui_ctx: egui::Context) -> Self {
        Self {
            egui_ctx,
            canvas_view_texture_id: None,
            scrollbars: CanvasPanelScrollbars {
                horizontal: Scrollbar::new(ScrollbarAxis::Horizontal),
                vertical: Scrollbar::new(ScrollbarAxis::Vertical),
            },
            tool_settings_on_last_draw: None,
            tool_on_last_draw: None,
        }
    }

    pub fn set_canvas_view_texture_id(&mut self, texture_id: egui::TextureId) {
        self.canvas_view_texture_id = Some(texture_id);
    }

    pub fn draw(&mut self, ui: &mut Ui, app_state: &mut AppState) {
        CentralPanel::default().show(ui, |ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let panel_rect = ui.available_rect_before_wrap();

            let canvas_size = egui::vec2(
                (panel_rect.width() - SCROLLBAR_TRACK_SIZE_PT).max(1.0),
                (panel_rect.height() - SCROLLBAR_TRACK_SIZE_PT).max(1.0),
            );

            let (canvas_view_rect, response) =
                ui.allocate_exact_size(canvas_size, egui::Sense::DRAG);
            app_state.canvas_view.dimensions =
                (canvas_view_rect * self.egui_ctx.pixels_per_point()).into();

            if let Some(canvas_view_texture_id) = self.canvas_view_texture_id {
                ui.painter().image(
                    canvas_view_texture_id,
                    canvas_view_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
            self.handle_canvas_view_input(ui, app_state, &response);

            self.draw_scrollbars(ui, app_state, panel_rect, canvas_view_rect);
        });
    }

    #[allow(clippy::similar_names)]
    fn draw_scrollbars(
        &mut self,
        ui: &mut Ui,
        app_state: &mut AppState,
        panel_rect: egui::Rect,
        canvas_view_rect: egui::Rect,
    ) {
        let horizontal_track = egui::Rect::from_min_max(
            egui::pos2(panel_rect.left(), canvas_view_rect.bottom()),
            egui::pos2(canvas_view_rect.right(), panel_rect.bottom()),
        );
        let vertical_track = egui::Rect::from_min_max(
            egui::pos2(canvas_view_rect.right(), panel_rect.top()),
            egui::pos2(panel_rect.right(), canvas_view_rect.bottom()),
        );
        let corner = egui::Rect::from_min_max(canvas_view_rect.max, panel_rect.max);

        let canvas_view_dim = app_state.canvas_view.dimensions;
        let canvas_dim = app_state.canvas.dimensions();

        let zoom = app_state.canvas_view.zoom();
        let pan_px = app_state.canvas_view.pan_px();

        // Calculate the viewport fractions, first just with respect to the canvas, then also
        // including the off-canvas scroll buffer.
        let canvas_x_viewport_fraction =
            canvas_view_dim.width() as f32 / (canvas_dim.width() as f32 * zoom);
        let full_x_viewport_fraction =
            canvas_x_viewport_fraction / (canvas_x_viewport_fraction + 1.0);
        let canvas_y_viewport_fraction =
            canvas_view_dim.height() as f32 / (canvas_dim.height() as f32 * zoom);
        let full_y_viewport_fraction =
            canvas_y_viewport_fraction / (canvas_y_viewport_fraction + 1.0);

        let updated_horizontal_pan = self.scrollbars.horizontal.draw(
            ui,
            horizontal_track,
            full_x_viewport_fraction,
            -pan_px.x / canvas_dim.width() as f32 + 0.5,
        );
        let updated_vertical_pan = self.scrollbars.vertical.draw(
            ui,
            vertical_track,
            full_y_viewport_fraction,
            -pan_px.y / canvas_dim.height() as f32 + 0.5,
        );

        if let Some(updated_horizontal_pan) = updated_horizontal_pan {
            app_state.canvas_view.set_pan_px_x(
                (0.5 - updated_horizontal_pan) * canvas_dim.width() as f32,
                &app_state.canvas,
            );
        }
        if let Some(updated_vertical_pan) = updated_vertical_pan {
            app_state.canvas_view.set_pan_px_y(
                (0.5 - updated_vertical_pan) * canvas_dim.height() as f32,
                &app_state.canvas,
            );
        }

        ui.painter().rect_filled(corner, 0.0, SCROLLBAR_TRACK_COLOR);
    }

    fn handle_canvas_view_input(
        &mut self,
        ui: &mut Ui,
        app_state: &mut AppState,
        response: &Response,
    ) {
        if response.hovered() {
            self.handle_scrolled(ui, app_state, response);
        }

        let redraw_for_same_coords_needed = ui.input(|i| {
            i.key_pressed(Key::ShiftLeft)
                || i.key_pressed(Key::ShiftRight)
                || i.key_released(Key::ShiftLeft)
                || i.key_released(Key::ShiftRight)
        }) || response.drag_started()
            || self.tool_settings_on_last_draw != Some(app_state.tool_settings);

        if self
            .tool_on_last_draw
            .is_some_and(|last_tool| last_tool != app_state.selected_tool())
        {
            app_state.commit_in_progress_strokes();
        }

        if response.drag_stopped() {
            let in_progress_position_count = app_state.in_progress_stroke_positions().len();

            // The curve tool involves multiple clicks for one tool use.
            let curve_in_progress = app_state.selected_tool() == Tool::Curve
                && in_progress_position_count > 0
                && in_progress_position_count < 3;

            if curve_in_progress {
                if let Some(last_canvas_drag_pos) = app_state.last_canvas_drag_pos() {
                    let mut pos_to_save = last_canvas_drag_pos;

                    if in_progress_position_count == 1 {
                        let shift_down =
                            ui.input(|i| i.key_down(Key::ShiftLeft) || i.key_down(Key::ShiftRight));
                        if shift_down {
                            pos_to_save = Self::snap_line_to_octant(
                                app_state.in_progress_stroke_positions()[0],
                                last_canvas_drag_pos,
                            );
                        }
                    }

                    app_state.push_in_progress_stroke_position(pos_to_save);
                }
            } else {
                app_state.commit_in_progress_strokes();
            }
        } else if response.dragged() || redraw_for_same_coords_needed {
            Self::handle_dragged(
                ui,
                app_state,
                response,
                response.dragged(),
                redraw_for_same_coords_needed,
            );
        }

        self.tool_settings_on_last_draw = Some(app_state.tool_settings);
        self.tool_on_last_draw = Some(app_state.selected_tool());
    }

    fn handle_scrolled(&mut self, ui: &Ui, app_state: &mut AppState, response: &Response) {
        let scroll_delta = ui.input(egui::InputState::translation_delta);
        if scroll_delta != Vec2::ZERO {
            let pan_delta = scroll_delta / app_state.canvas_view.zoom();
            app_state.canvas_view.set_pan_px(
                app_state.canvas_view.pan_px() + pan_delta,
                &app_state.canvas,
            );
        }

        let zoom_delta = ui.input(egui::InputState::zoom_delta);
        #[allow(clippy::float_cmp)]
        if zoom_delta != 1.0 {
            let old_zoom = app_state.canvas_view.zoom();
            let new_zoom = (old_zoom * zoom_delta).clamp(MIN_ZOOM, MAX_ZOOM);

            let px_per_pt = self.egui_ctx.pixels_per_point();
            let cursor_pos_px = (ui
                .input(|i| i.pointer.hover_pos())
                .unwrap_or_else(|| response.rect.center())
                - response.rect.min)
                * px_per_pt;

            let canvas_view_dim = app_state.canvas_view.dimensions;
            let view_center = egui::vec2(
                canvas_view_dim.width() as f32,
                canvas_view_dim.height() as f32,
            ) * 0.5;
            let cursor_offset = cursor_pos_px - view_center;

            let zoom_factor_delta = 1.0 / new_zoom - 1.0 / old_zoom;
            let pan_delta = cursor_offset * zoom_factor_delta;

            app_state.canvas_view.set_pan_and_zoom(
                app_state.canvas_view.pan_px() + pan_delta,
                new_zoom,
                &app_state.canvas,
            );
        }
    }

    fn handle_dragged(
        ui: &mut Ui,
        app_state: &mut AppState,
        canvas_response: &Response,
        dragging_on_canvas: bool,
        redraw_for_same_coords_needed: bool,
    ) {
        if let (Some(cursor_pos), any_mouse_down, secondary_mouse_down, shift_key_down) =
            ui.input(|i| {
                (
                    i.pointer.interact_pos(),
                    i.pointer.any_down(),
                    i.pointer.secondary_down(),
                    i.keys_down.contains(&Key::ShiftLeft) || i.keys_down.contains(&Key::ShiftRight),
                )
            })
        {
            let interact_canvas_pos = if dragging_on_canvas {
                let relative_pos = cursor_pos - canvas_response.rect.min;
                CanvasPos::from_panel_pos(relative_pos, canvas_response.rect, app_state)
            } else if let Some(last_canvas_drag_pos) = app_state.last_canvas_drag_pos() {
                last_canvas_drag_pos
            } else {
                return;
            };

            let selected_tool = app_state.selected_tool();

            // Ignore repeated drag events over the same pixel, and skip everything
            // if the selected layer is disabled when using a tool that that matters for.
            let skip_because_layer_disabled = selected_tool != Tool::ColorPicker
                && !app_state
                    .canvas
                    .layer_stack()
                    .selected_layer()
                    .is_some_and(|layer| layer.enabled);
            let skip_stroke = skip_because_layer_disabled
                || (!redraw_for_same_coords_needed
                    && app_state
                        .last_canvas_drag_pos()
                        .is_some_and(|last_drag_pos| last_drag_pos == interact_canvas_pos));

            if !skip_stroke {
                let handler_params = ToolHandlerParams {
                    app_state,
                    interact_canvas_pos,
                    shift_key_down,
                    any_mouse_down,
                    secondary_mouse_down,
                };

                match selected_tool {
                    Tool::Paintbrush => {
                        let prev_pos = app_state
                            .last_canvas_drag_pos()
                            .unwrap_or(interact_canvas_pos);
                        app_state.canvas.staging_layer_mut().stroke_line(
                            prev_pos,
                            interact_canvas_pos,
                            &app_state.tool_settings,
                            // Use the background color if right click is down and the foreground color otherwise.
                            secondary_mouse_down,
                        );
                    }
                    Tool::Eraser => {
                        let prev_pos = app_state
                            .last_canvas_drag_pos()
                            .unwrap_or(interact_canvas_pos);
                        app_state.canvas.layer_stack_mut().stroke_eraser(
                            prev_pos,
                            interact_canvas_pos,
                            &app_state.tool_settings,
                        );
                    }
                    Tool::ColorPicker => Self::handle_color_picker_tool(handler_params),
                    Tool::PaintBucket => {
                        app_state.canvas.layer_stack_mut().bucket_fill(
                            interact_canvas_pos,
                            &app_state.tool_settings,
                            secondary_mouse_down,
                        );
                    }
                    Tool::Line => Self::handle_line_tool(handler_params),
                    Tool::Curve => Self::handle_curve_tool(handler_params),
                    Tool::Rectangle => {
                        Self::handle_shape_tool(handler_params, &DrawableShape::Rect);
                    }
                    Tool::Ellipse => {
                        Self::handle_shape_tool(handler_params, &DrawableShape::Ellipse);
                    }
                }
            }

            app_state.set_last_canvas_drag_pos(interact_canvas_pos);
        }
    }

    fn handle_color_picker_tool(params: ToolHandlerParams) {
        let ToolHandlerParams {
            app_state,
            interact_canvas_pos,
            secondary_mouse_down,
            ..
        } = params;

        let picked_color = app_state
            .canvas
            .layer_stack()
            .get_color_at_pos(interact_canvas_pos);
        if let Some(picked_color) = picked_color {
            if secondary_mouse_down {
                app_state.tool_settings.background_color = picked_color;
            } else {
                app_state.tool_settings.foreground_color = picked_color;
            }
        }
        app_state.set_selected_tool(app_state.prev_selected_tool());
    }

    fn handle_line_tool(params: ToolHandlerParams) {
        let ToolHandlerParams {
            app_state,
            interact_canvas_pos,
            shift_key_down,
            secondary_mouse_down,
            ..
        } = params;

        if app_state.in_progress_stroke_positions().is_empty() {
            app_state.push_in_progress_stroke_position(interact_canvas_pos);
        }
        app_state.canvas.staging_layer_mut().clear();

        let in_progress_stroke_positions = app_state.in_progress_stroke_positions().clone();

        let end_pos = if shift_key_down {
            Self::snap_line_to_octant(in_progress_stroke_positions[0], interact_canvas_pos)
        } else {
            interact_canvas_pos
        };

        app_state.canvas.staging_layer_mut().stroke_line(
            in_progress_stroke_positions[0],
            end_pos,
            &app_state.tool_settings,
            secondary_mouse_down,
        );
    }

    fn handle_curve_tool(params: ToolHandlerParams) {
        let ToolHandlerParams {
            app_state,
            interact_canvas_pos,
            shift_key_down,
            any_mouse_down,
            secondary_mouse_down,
        } = params;

        if app_state.in_progress_stroke_positions().is_empty() {
            app_state.push_in_progress_stroke_position(interact_canvas_pos);
        }
        app_state.canvas.staging_layer_mut().clear();

        let mut stroke_positions = app_state.in_progress_stroke_positions().clone();
        if any_mouse_down {
            stroke_positions.push(interact_canvas_pos);
        }
        if stroke_positions.len() == 3 {
            stroke_positions.push(interact_canvas_pos);
        }

        match stroke_positions.len() {
            0 | 1 | 3 => unreachable!(),
            2 => {
                let snapped_end_pos = if shift_key_down && any_mouse_down {
                    Self::snap_line_to_octant(stroke_positions[0], stroke_positions[1])
                } else {
                    stroke_positions[1]
                };

                app_state.canvas.staging_layer_mut().stroke_line(
                    stroke_positions[0],
                    snapped_end_pos,
                    &app_state.tool_settings,
                    secondary_mouse_down,
                );
            }
            _ => {
                app_state.canvas.staging_layer_mut().stroke_curve(
                    stroke_positions[0],
                    stroke_positions[2],
                    stroke_positions[3],
                    stroke_positions[1],
                    &app_state.tool_settings,
                    secondary_mouse_down,
                );
            }
        }
    }

    fn handle_shape_tool(params: ToolHandlerParams, shape: &DrawableShape) {
        let ToolHandlerParams {
            app_state,
            interact_canvas_pos,
            shift_key_down,
            secondary_mouse_down,
            ..
        } = params;

        if app_state.in_progress_stroke_positions().is_empty() {
            app_state.push_in_progress_stroke_position(interact_canvas_pos);
        }
        app_state.canvas.staging_layer_mut().clear();

        let start_corner = app_state.in_progress_stroke_positions()[0];
        let adjusted_cursor_corner = if shift_key_down {
            let x_diff = interact_canvas_pos.x - start_corner.x;
            let y_diff = interact_canvas_pos.y - start_corner.y;
            let smallest_abs_diff = x_diff.abs().min(y_diff.abs());

            let x_direction = x_diff.signum();
            let y_direction = y_diff.signum();

            let new_diff = CanvasPos {
                x: x_direction * smallest_abs_diff,
                y: y_direction * smallest_abs_diff,
            };

            start_corner + new_diff
        } else {
            interact_canvas_pos
        };

        app_state.canvas.staging_layer_mut().stroke_shape(
            start_corner,
            adjusted_cursor_corner,
            &app_state.tool_settings,
            shape,
            secondary_mouse_down,
        );
    }

    fn snap_line_to_octant(start: CanvasPos, cursor: CanvasPos) -> CanvasPos {
        let dx = (cursor.x - start.x) as f32;
        let dy = (cursor.y - start.y) as f32;

        if dx == 0.0 && dy == 0.0 {
            return start;
        }

        // Angle of the cursor, rounded to the nearest multiple of 45°.
        let snapped = (dy.atan2(dx) / FRAC_PI_4).round() * FRAC_PI_4;
        let (dir_y, dir_x) = snapped.sin_cos();

        // Project the cursor vector onto the snapped direction.
        // Since the snapped direction is within 22.5° of the cursor, this is >= 0.
        let len = dx * dir_x + dy * dir_y;

        CanvasPos {
            x: (start.x as f32 + dir_x * len).floor() as i32,
            y: (start.y as f32 + dir_y * len).floor() as i32,
        }
    }
}

struct ToolHandlerParams<'a> {
    app_state: &'a mut AppState,
    interact_canvas_pos: CanvasPos,
    shift_key_down: bool,
    any_mouse_down: bool,
    secondary_mouse_down: bool,
}
