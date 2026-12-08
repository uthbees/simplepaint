mod app_state;
mod display;
mod gpu;
pub mod utils;

use crate::app_state::{DEFAULT_CANVAS_HEIGHT, DEFAULT_CANVAS_WIDTH};
use crate::utils::dimensions::DimensionsPxNonzero;
use app_state::AppState;
use display::Display;
use egui::ViewportId;
use egui_wgpu::winit::Painter;
use egui_wgpu::{SurfaceConfig, WgpuConfiguration};
use egui_winit::State as EguiWinitState;
use gpu::CanvasGpu;
use std::num::NonZeroU32;
use std::path::Path;
use std::sync::Arc;
use wgpu::PresentMode;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowId};

const BASE_WINDOW_TITLE: &str = "SimplePaint";

#[derive(Default)]
pub struct App {
    /// `None` until `resumed()` fires and we have a window.
    app: Option<AppInner>,
}

struct AppInner {
    window: Arc<Window>,
    painter: Painter,
    egui_state: EguiWinitState,
    canvas_gpu: CanvasGpu,
    display: Display,
    app_state: AppState,
    last_title_update_state: TitleUpdateState,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // Initialize the window only once.
        if self.app.is_some() {
            return;
        }

        let title_update_state = TitleUpdateState::default();

        let window_attrs = Window::default_attributes()
            .with_title(AppInner::build_window_title(&title_update_state))
            .with_inner_size(LogicalSize::new(1200.0, 800.0))
            .with_min_inner_size(LogicalSize::new(800.0, 300.0))
            .with_visible(false);
        let window = Arc::new(
            event_loop
                .create_window(window_attrs)
                .expect("Failed to create window"),
        );

        // Build egui context and winit state.
        let viewport_id = ViewportId::ROOT;
        let egui_ctx = egui::Context::default();
        egui_ctx.all_styles_mut(|style| {
            for font_id in style.text_styles.values_mut() {
                font_id.size = (font_id.size * 1.25).round();
            }
        });
        egui_material_icons::initialize(&egui_ctx);

        let egui_state = EguiWinitState::new(
            egui_ctx.clone(),
            viewport_id,
            event_loop,
            Some(window.scale_factor() as f32),
            window.theme(),
            None,
        );

        // Initialize the egui-wgpu Painter. (This creates a wgpu instance.)
        let mut painter = pollster::block_on(Painter::new(
            egui_ctx.clone(),
            WgpuConfiguration {
                surface: SurfaceConfig {
                    present_mode: PresentMode::AutoNoVsync,
                    desired_maximum_frame_latency: Some(1),
                },
                ..WgpuConfiguration::default()
            },
            false,
            egui_wgpu::RendererOptions::default(),
        ));

        // Attach the window surface and initialize the device/queue.
        pollster::block_on(painter.set_window(viewport_id, Some(Arc::clone(&window))))
            .expect("Failed to set painter window");

        let render_state = painter
            .render_state()
            .expect("RenderState should be available after set_window");

        let canvas_dimensions =
            DimensionsPxNonzero::new(DEFAULT_CANVAS_WIDTH, DEFAULT_CANVAS_HEIGHT);

        let mut canvas_gpu = CanvasGpu::new(
            render_state,
            canvas_dimensions,
            DimensionsPxNonzero::new(1, 1), // temp value for initialization
        );

        let app_state = AppState::new(&mut canvas_gpu, canvas_dimensions);

        let mut display = Display::new(egui_ctx, &app_state);
        display.register_canvas_view_texture_id(canvas_gpu.canvas_view().texture_id());

        self.app = Some(AppInner {
            window,
            painter,
            egui_state,
            canvas_gpu,
            display,
            app_state,
            last_title_update_state: title_update_state,
        });
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(app) = self.app.as_mut() else {
            return;
        };

        app.window_event(event_loop, &event);
    }
}

impl AppInner {
    fn window_event(&mut self, event_loop: &ActiveEventLoop, event: &WindowEvent) {
        match event {
            WindowEvent::RedrawRequested => {
                self.render_frame(event_loop);
            }
            WindowEvent::Resized(new_size) => {
                if let (Some(w), Some(h)) = (
                    NonZeroU32::new(new_size.width),
                    NonZeroU32::new(new_size.height),
                ) {
                    self.painter.on_window_resized(ViewportId::ROOT, w, h);
                    self.render_frame(event_loop);
                }
            }
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            _ => {
                // Forward all other events to egui.
                let egui_response = self.egui_state.on_window_event(&self.window, event);
                if egui_response.repaint {
                    self.window.request_redraw();
                }
            }
        }
    }

    pub fn render_frame(&mut self, event_loop: &ActiveEventLoop) {
        let raw_input = self.egui_state.take_egui_input(&self.window);
        let egui_ctx = self.egui_state.egui_ctx().clone();

        let mut action_request_flags = ActionRequestFlags::default();

        let full_output = egui_ctx.run_ui(raw_input, |ui| {
            self.display.draw(
                ui,
                &mut self.app_state,
                &mut self.canvas_gpu,
                &mut action_request_flags,
            );
        });

        if action_request_flags.close_window.is_some() {
            event_loop.exit();
        }

        self.update_window_title();

        self.canvas_gpu
            .canvas_view()
            .update_size(self.app_state.canvas_view.dimensions);
        self.canvas_gpu.camera().update(&self.app_state);

        self.canvas_gpu
            .layers()
            .sync_cpu_canvas_updates(&mut self.app_state);

        // Render the canvas texture onto the canvas view texture with the pan/zoom shader
        // and layer enable/disable configuration.
        self.canvas_gpu.render_canvas_view(&self.app_state.canvas);

        // Handle egui platform output (cursor, clipboard, etc.).
        self.egui_state.handle_platform_output_with_event_loop(
            &self.window,
            event_loop,
            full_output.platform_output,
        );

        let pixels_per_point = egui_ctx.pixels_per_point();
        let clipped_primitives = egui_ctx.tessellate(full_output.shapes, pixels_per_point);
        let mut textures_delta = full_output.textures_delta;

        self.painter.paint_and_update_textures(
            ViewportId::ROOT,
            pixels_per_point,
            [0.1, 0.1, 0.1, 1.0],
            &clipped_primitives,
            &mut textures_delta,
            vec![],
            &self.window,
        );

        if egui_ctx.has_requested_repaint() {
            self.window.request_redraw();
        }

        // Make the window visible (if this is the first render).
        if !self.window.is_visible().unwrap_or(true) {
            self.window.set_visible(true);
        }
    }

    fn update_window_title(&mut self) {
        let title_update_state = TitleUpdateState {
            canvas_changed_since_last_save: self
                .app_state
                .canvas
                .layer_stack()
                .changed_since_last_save,
            image_file_path: self.app_state.image_file_path.clone(),
        };
        if self.last_title_update_state != title_update_state {
            self.window
                .set_title(&Self::build_window_title(&title_update_state));
            self.last_title_update_state = title_update_state;
        }
    }

    fn build_window_title(title_update_state: &TitleUpdateState) -> String {
        let unsaved_marker = if title_update_state.canvas_changed_since_last_save {
            "*"
        } else {
            ""
        };

        if let Some(image_file_path) = &title_update_state.image_file_path {
            let file_name = Path::new(image_file_path)
                .file_name()
                .unwrap_or("(Unreadable filename)".as_ref())
                .to_str()
                .unwrap_or("(Unreadable filename)")
                .to_string();

            format!("{file_name}{unsaved_marker} – {BASE_WINDOW_TITLE}")
        } else {
            format!("Unsaved Image{unsaved_marker} – {BASE_WINDOW_TITLE}")
        }
    }
}

#[derive(Default)]
struct ActionRequestFlags {
    close_window: Option<()>,
}

#[derive(Default, Eq, PartialEq)]
struct TitleUpdateState {
    canvas_changed_since_last_save: bool,
    image_file_path: Option<String>,
}
