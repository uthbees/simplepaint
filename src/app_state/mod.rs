use crate::app_state::canvas::Canvas;
use crate::app_state::canvas::canvas_pos::CanvasPos;
use crate::gpu::CanvasGpu;
use crate::utils::dimensions::DimensionsPxNonzero;
use egui::{Rgba, Vec2};
use egui_material_icons::{MaterialIcon, icons};
use std::collections::VecDeque;
use std::num::NonZeroU32;
use std::slice::Iter;

pub mod canvas;

// Note: wgpu only safely supports a texture size of 8192. To support larger canvases, we'd probably
// want to use multiple textures per layer. That's definitely not a priority, though, since the
// memory usage starts getting really high at that point anyway.
pub const MAX_CANVAS_HEIGHT: u32 = 8192;
pub const MAX_CANVAS_WIDTH: u32 = 8192;

pub const DEFAULT_CANVAS_HEIGHT: u32 = 2000;
pub const DEFAULT_CANVAS_WIDTH: u32 = 2000;

pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 10.0;

/// Manages the user-determined parts of state, including temporary uncommitted values
/// where necessary. Does not manage rendering, layout, or other technical aspects of the app,
/// and does not contain any handles to managers of those aspects.
pub struct AppState {
    selected_tool: Tool,
    prev_selected_tool: Tool,
    pub tool_settings: ToolSettings,

    recent_colors: VecDeque<Option<Rgba>>,
    pub palette_colors: [Rgba; 10],

    pub canvas: Canvas,
    pub canvas_view: CanvasView,

    pub image_file_path: Option<String>,

    pub editing_selected_layer_name: bool,
    last_canvas_drag_pos: Option<CanvasPos>,
    /// Previous positions that are part of the stroke currently being drawn, for applicable
    /// types of strokes (e.g. line, curve).
    in_progress_stroke_positions: Vec<CanvasPos>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Paintbrush,
    Eraser,
    ColorPicker,
    PaintBucket,
    Line,
    Curve,
    Rectangle,
    Ellipse,
}

impl Tool {
    pub fn iter_with_labels() -> Iter<'static, ToolWithLabels> {
        static TOOLS: [ToolWithLabels; 8] = [
            ToolWithLabels {
                tool: Tool::Paintbrush,
                short_label: "Brush",
                full_label: "Paintbrush",
                icon: icons::ICON_BRUSH,
            },
            ToolWithLabels {
                tool: Tool::Eraser,
                short_label: "Eraser",
                full_label: "Eraser",
                icon: icons::ICON_INK_ERASER,
            },
            ToolWithLabels {
                tool: Tool::ColorPicker,
                short_label: "Picker",
                full_label: "Color Picker",
                icon: icons::ICON_COLORIZE,
            },
            ToolWithLabels {
                tool: Tool::PaintBucket,
                short_label: "Fill",
                full_label: "Bucket Fill",
                icon: icons::ICON_FORMAT_COLOR_FILL,
            },
            ToolWithLabels {
                tool: Tool::Line,
                short_label: "Line",
                full_label: "Line",
                icon: icons::ICON_DIAGONAL_LINE,
            },
            ToolWithLabels {
                tool: Tool::Curve,
                short_label: "Curve",
                full_label: "Curve",
                icon: icons::ICON_LINE_CURVE,
            },
            ToolWithLabels {
                tool: Tool::Rectangle,
                short_label: "Rect",
                full_label: "Rectangle",
                icon: icons::ICON_RECTANGLE,
            },
            ToolWithLabels {
                tool: Tool::Ellipse,
                short_label: "Ellipse",
                full_label: "Ellipse",
                icon: icons::ICON_CIRCLE,
            },
        ];
        TOOLS.iter()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ToolWithLabels {
    pub tool: Tool,
    pub short_label: &'static str,
    pub full_label: &'static str,
    pub icon: MaterialIcon,
}

/// Settings that affect the usage of tools.
#[derive(Clone, Copy, PartialEq)]
pub struct ToolSettings {
    pub anti_alias: bool,
    pub stroke_width: NonZeroU32,
    pub foreground_color: Rgba,
    pub background_color: Rgba,

    pub fill_tolerance: u8,
    pub shape_fill_mode: ShapeFillMode,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum ShapeFillMode {
    None,
    Foreground,
    Background,
}

pub struct CanvasView {
    pub dimensions: DimensionsPxNonzero,
    /// The x/y pan offset of the center of the canvas from the center of the panel.
    /// Measured in canvas pixels. (0, 0) puts the center of the canvas in the center of the panel.
    pan_px: Vec2,
    /// Canvas zoom. Larger numbers zoom in, smaller numbers zoom out.
    /// 1 is 1:1 screen px:canvas px, 2 is 2:1 screen px:canvas px, 0.5 is 1:2 screen px:canvas px.
    zoom: f32,
}

impl AppState {
    pub fn new(canvas_gpu: &mut CanvasGpu, canvas_dimensions: DimensionsPxNonzero) -> AppState {
        let mut recent_colors = VecDeque::with_capacity(10);
        recent_colors.resize(10, None);

        AppState {
            selected_tool: Tool::Paintbrush,
            prev_selected_tool: Tool::Paintbrush,
            tool_settings: ToolSettings {
                anti_alias: true,
                stroke_width: NonZeroU32::new(3).expect("3 != 0"),
                foreground_color: Rgba::BLACK,
                background_color: Rgba::WHITE,
                fill_tolerance: 0,
                shape_fill_mode: ShapeFillMode::None,
            },
            recent_colors,
            palette_colors: [
                Rgba::BLACK,
                Rgba::WHITE,
                Rgba::from_rgb(1.0, 0.0, 0.0),
                Rgba::from_rgb(0.0, 1.0, 0.0),
                Rgba::from_rgb(0.0, 0.0, 1.0),
                Rgba::from_rgb(1.0, 1.0, 0.0),
                Rgba::from_rgb(1.0, 0.0, 1.0),
                Rgba::from_rgb(0.0, 1.0, 1.0),
                Rgba::from_rgb(1.0, 0.5, 0.0),
                Rgba::from_rgb(0.5, 0.0, 0.5),
            ],
            canvas: Canvas::new(canvas_gpu, canvas_dimensions),
            canvas_view: CanvasView::new(),
            image_file_path: None,
            editing_selected_layer_name: false,
            last_canvas_drag_pos: None,
            in_progress_stroke_positions: vec![],
        }
    }

    pub fn selected_tool(&self) -> Tool {
        self.selected_tool
    }

    pub fn prev_selected_tool(&self) -> Tool {
        self.prev_selected_tool
    }

    pub fn set_selected_tool(&mut self, new_tool: Tool) {
        if self.selected_tool != new_tool {
            self.prev_selected_tool = self.selected_tool;
            self.selected_tool = new_tool;
        }
    }

    pub fn last_canvas_drag_pos(&self) -> Option<CanvasPos> {
        self.last_canvas_drag_pos
    }

    pub fn set_last_canvas_drag_pos(&mut self, new_canvas_drag_pos: CanvasPos) {
        self.last_canvas_drag_pos = Some(new_canvas_drag_pos);
    }

    pub fn in_progress_stroke_positions(&self) -> &Vec<CanvasPos> {
        &self.in_progress_stroke_positions
    }

    pub fn push_in_progress_stroke_position(&mut self, new_pos: CanvasPos) {
        self.in_progress_stroke_positions.push(new_pos);
    }

    pub fn commit_in_progress_strokes(&mut self) {
        self.canvas.commit_staging_layer();

        self.last_canvas_drag_pos = None;
        self.in_progress_stroke_positions.clear();
    }

    pub fn get_recent_colors(&self) -> Vec<Option<Rgba>> {
        self.recent_colors.iter().copied().collect::<Vec<_>>()
    }

    /// Adds a color to the front of the recent colors list, deduplicating and
    /// capping at 10.
    pub fn push_recent_color(&mut self, new_color: Rgba) {
        // Remove any existing recent color that is within epsilon of the new color.
        let epsilon = 0.00001;
        self.recent_colors.retain(|recent| {
            match recent {
                Some(existing) => {
                    let a = existing.to_array();
                    let b = new_color.to_array();

                    // Check if all RGBA channels are within epsilon of each other
                    let is_close = a
                        .iter()
                        .zip(b.iter())
                        .all(|(x, y)| (x - y).abs() <= epsilon);

                    // Keep items that are NOT close (i.e., remove duplicates)
                    !is_close
                }
                None => true,
            }
        });

        self.recent_colors.insert(0, Some(new_color));
        self.recent_colors.resize(10, None);
    }
}

impl CanvasView {
    fn new() -> Self {
        Self {
            dimensions: DimensionsPxNonzero::new(1, 1),
            pan_px: Vec2::ZERO,
            zoom: 1.0,
        }
    }

    pub fn pan_px(&self) -> Vec2 {
        self.pan_px
    }

    pub fn zoom(&self) -> f32 {
        self.zoom
    }

    pub fn set_pan_px(&mut self, pan_px: Vec2, canvas: &Canvas) {
        self.pan_px = pan_px;
        self.clamp_pan(canvas);
    }

    pub fn set_pan_px_x(&mut self, pan_px_x: f32, canvas: &Canvas) {
        self.pan_px.x = pan_px_x;
        self.clamp_pan(canvas);
    }

    pub fn set_pan_px_y(&mut self, pan_px_y: f32, canvas: &Canvas) {
        self.pan_px.y = pan_px_y;
        self.clamp_pan(canvas);
    }

    pub fn set_zoom(&mut self, zoom: f32, canvas: &Canvas) {
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.clamp_pan(canvas);
    }

    /// Allows setting both pan and zoom at the same time, only clamping after setting both.
    pub fn set_pan_and_zoom(&mut self, pan_px: Vec2, zoom: f32, canvas: &Canvas) {
        self.pan_px = pan_px;
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.clamp_pan(canvas);
    }

    /// Clamps the pan to prevent the edges of the canvas from going beyond the center of the panel.
    pub fn clamp_pan(&mut self, canvas: &Canvas) {
        let canvas_dim = canvas.dimensions();

        let half_w = canvas_dim.width() as f32 * 0.5;
        let half_h = canvas_dim.height() as f32 * 0.5;

        self.pan_px.x = self.pan_px.x.clamp(-half_w, half_w);
        self.pan_px.y = self.pan_px.y.clamp(-half_h, half_h);
    }

    /// Calculates the current normalization factors for the canvas view. These factors can be
    /// multiplied with the starting uvs (numbers ranging linearly from 0 to 1 across the
    /// canvas panel coordinates) to normalize the points to a canvas with the proper aspect ratio
    /// and a 1:1 canvas pixel:screen pixel scale.
    /// Note that these factors do not account for zooming or panning.
    pub fn get_normalization_factors(&self, canvas: &Canvas) -> [f32; 2] {
        let canvas_dim = canvas.dimensions();

        [
            self.dimensions.width() as f32 / canvas_dim.width() as f32,
            self.dimensions.height() as f32 / canvas_dim.height() as f32,
        ]
    }
}
