use crate::app_state::ToolSettings;
use crate::app_state::canvas::canvas_pos::CanvasPos;
use crate::app_state::canvas::layer::{Layer, LayerId};
use crate::gpu::CanvasGpu;
use crate::utils::dimensions::DimensionsPxNonzero;
use egui::Rgba;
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

    pub fn stroke_paintbrush(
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

        let stroke = Stroke {
            width: tool_settings.stroke_width as f32,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };

        let active_color = Self::get_active_color(tool_settings, use_bg_color);
        self.layer
            .stroke_path(&path, &stroke, tool_settings, active_color, pos1, pos2);
    }

    pub fn get_active_color(tool_settings: &ToolSettings, use_bg_color: bool) -> Rgba {
        if use_bg_color {
            tool_settings.background_color
        } else {
            tool_settings.foreground_color
        }
    }

    pub fn center_coords_in_pixel(coords: CanvasPos) -> (f32, f32) {
        (coords.x as f32 + 0.5, coords.y as f32 + 0.5)
    }
}
