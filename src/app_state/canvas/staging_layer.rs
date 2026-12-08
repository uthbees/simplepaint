use crate::app_state::canvas::canvas_pos::CanvasPos;
use crate::app_state::canvas::layer::{Layer, LayerId};
use crate::app_state::{ShapeFillMode, ToolSettings};
use crate::gpu::CanvasGpu;
use crate::utils::dimensions::DimensionsPxNonzero;
use tiny_skia::{Color, LineCap, LineJoin, PathBuilder, Stroke};

pub const STAGING_LAYER_ID: LayerId = LayerId(-1);

/// A reserved layer for holding in-progress draw actions.
pub struct StagingLayer {
    dimensions: DimensionsPxNonzero,
    layer: Layer,
}

impl StagingLayer {
    pub fn new(canvas_gpu: &mut CanvasGpu, dimensions: DimensionsPxNonzero) -> Self {
        Self {
            dimensions,
            layer: Layer::new(
                canvas_gpu,
                dimensions,
                "Staging Layer".to_owned(),
                STAGING_LAYER_ID,
                Color::TRANSPARENT,
            ),
        }
    }

    #[allow(dead_code)]
    pub fn layer(&self) -> &Layer {
        &self.layer
    }

    pub fn layer_mut(&mut self) -> &mut Layer {
        &mut self.layer
    }

    pub fn resize(&mut self, canvas_gpu: &mut CanvasGpu, new_dimensions: DimensionsPxNonzero) {
        self.dimensions = new_dimensions;
        self.layer.resize(canvas_gpu, new_dimensions);
    }

    pub fn clear(&mut self) {
        self.layer.clear();
    }

    pub fn stroke_line(
        &mut self,
        pos1: CanvasPos,
        pos2: CanvasPos,
        tool_settings: &ToolSettings,
        use_bg_color: bool,
    ) {
        let (x1, y1) = Self::center_coords_in_pixel(pos1);
        let (x2, y2) = Self::center_coords_in_pixel(pos2);

        let mut pb = PathBuilder::new();
        pb.move_to(x1, y1);
        pb.line_to(x2, y2);
        let Some(path) = pb.finish() else {
            return;
        };

        self.stroke_path(path, tool_settings, use_bg_color, false);
    }

    pub fn stroke_curve(
        &mut self,
        end_1: CanvasPos,
        control_1: CanvasPos,
        control_2: CanvasPos,
        end_2: CanvasPos,
        tool_settings: &ToolSettings,
        use_bg_color: bool,
    ) {
        let (end_1_x, end_1_y) = Self::center_coords_in_pixel(end_1);
        let (control_1_x, control_1_y) = Self::center_coords_in_pixel(control_1);
        let (control_2_x, control_2_y) = Self::center_coords_in_pixel(control_2);
        let (end_2_x, end_2_y) = Self::center_coords_in_pixel(end_2);

        let mut pb = PathBuilder::new();
        pb.move_to(end_1_x, end_1_y);
        pb.cubic_to(
            end_2_x,
            end_2_y,
            control_1_x,
            control_1_y,
            control_2_x,
            control_2_y,
        );
        let Some(path) = pb.finish() else {
            return;
        };

        self.stroke_path(path, tool_settings, use_bg_color, false);
    }

    pub fn stroke_shape(
        &mut self,
        pos1: CanvasPos,
        pos2: CanvasPos,
        tool_settings: &ToolSettings,
        shape: &DrawableShape,
        use_bg_color: bool,
    ) {
        let (x1, y1) = (pos1.x as f32, pos1.y as f32);
        let (x2, y2) = (pos2.x as f32, pos2.y as f32);

        let mut left = x1.min(x2);
        let mut top = y1.min(y2);
        let mut right = x1.max(x2);
        let mut bottom = y1.max(y2);

        let min_edge_to_edge = (right - left + 1.0).min(bottom - top + 1.0);

        let use_raw_path = tool_settings.shape_fill_mode == ShapeFillMode::Foreground
            || min_edge_to_edge <= tool_settings.stroke_width.get() as f32;

        if !use_raw_path {
            let half_width = tool_settings.stroke_width.get() as f32 / 2.0;
            left += half_width;
            top += half_width;
            right -= half_width;
            bottom -= half_width;
        }

        right += 1.0;
        bottom += 1.0;

        let Some(rect) = tiny_skia::Rect::from_ltrb(left, top, right, bottom) else {
            return;
        };

        // If we're going to be using the raw path for the edge stroke, any background fill
        // would get completely covered, so we can skip drawing it.
        if tool_settings.shape_fill_mode == ShapeFillMode::Background && !use_raw_path {
            let mut pb = PathBuilder::new();
            match shape {
                DrawableShape::Rect => pb.push_rect(rect),
                DrawableShape::Ellipse => pb.push_oval(rect),
            }
            if let Some(fill_path) = pb.finish() {
                self.stroke_path(fill_path, tool_settings, !use_bg_color, true);
            }
        }

        let mut pb = PathBuilder::new();
        match shape {
            DrawableShape::Rect => pb.push_rect(rect),
            DrawableShape::Ellipse => pb.push_oval(rect),
        }
        let Some(edge_path) = pb.finish() else {
            return;
        };

        self.stroke_path(edge_path, tool_settings, use_bg_color, use_raw_path);
    }

    fn stroke_path(
        &mut self,
        path: tiny_skia::Path,
        tool_settings: &ToolSettings,
        use_bg_color: bool,
        use_raw_path: bool,
    ) {
        let stroke = Stroke {
            width: tool_settings.stroke_width.get() as f32,
            line_cap: LineCap::Round,
            line_join: LineJoin::Miter,
            ..Stroke::default()
        };

        let base_color = if use_bg_color {
            tool_settings.background_color
        } else {
            tool_settings.foreground_color
        };

        self.layer
            .stroke_path(path, &stroke, tool_settings, base_color, use_raw_path);
    }

    pub fn center_coords_in_pixel(coords: CanvasPos) -> (f32, f32) {
        (coords.x as f32 + 0.5, coords.y as f32 + 0.5)
    }
}

pub enum DrawableShape {
    Rect,
    Ellipse,
}
