//! The egui layer over poocha's wgpu renderer.
//!
//! poocha-render owns the surface and the main render loop. This
//! layer draws the overlay UI on top of the terminal frame in a
//! second render pass on the same surface texture.

use egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor, wgpu};
use egui_winit::{State, winit};

/// The GPU resources the binary passes to `paint`. poocha-render
/// provides them during the overlay step.
pub struct PaintContext<'a> {
    /// The wgpu device.
    pub device: &'a wgpu::Device,
    /// The wgpu queue.
    pub queue: &'a wgpu::Queue,
    /// The command encoder of the current frame.
    pub encoder: &'a mut wgpu::CommandEncoder,
    /// The surface texture view of the current frame.
    pub view: &'a wgpu::TextureView,
    /// The physical width of the surface in pixels.
    pub width_px: u32,
    /// The physical height of the surface in pixels.
    pub height_px: u32,
}

/// How egui answered a winit event.
#[derive(Clone, Copy, Debug, Default)]
pub struct EventResponse {
    /// True when egui consumed the event; the binary then skips
    /// terminal input for it.
    pub consumed: bool,
    /// True when egui needs a repaint because of the event. The
    /// binary then requests a window redraw.
    pub repaint: bool,
}

/// The egui layer: state, context, and renderer.
pub struct EguiLayer {
    ctx: egui::Context,
    state: State,
    renderer: Renderer,
    prepared: Option<Prepared>,
    pixels_per_point: f32,
}

/// A frame ready to paint. Texture updates are already applied.
struct Prepared {
    prims: Vec<egui::ClippedPrimitive>,
    free: Vec<egui::TextureId>,
    screen: ScreenDescriptor,
}

impl EguiLayer {
    /// Creates the layer for a window on poocha's wgpu device.
    pub fn new(
        window: &winit::window::Window,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
    ) -> EguiLayer {
        let ctx = egui::Context::default();
        let state = State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            window,
            None,
            None,
            None,
        );
        let renderer = Renderer::new(device, format, RendererOptions::default());
        let pixels_per_point = egui_winit::pixels_per_point(&ctx, window);
        EguiLayer {
            ctx,
            state,
            renderer,
            prepared: None,
            pixels_per_point,
        }
    }

    /// The egui context, for repaint requests.
    pub fn context(&self) -> &egui::Context {
        &self.ctx
    }

    /// Feeds a winit event to egui. The response tells the binary
    /// whether egui consumed the event and whether it needs a
    /// repaint.
    pub fn on_window_event(
        &mut self,
        window: &winit::window::Window,
        event: &winit::event::WindowEvent,
    ) -> EventResponse {
        let response = self.state.on_window_event(window, event);
        EventResponse {
            consumed: response.consumed,
            repaint: response.repaint,
        }
    }

    /// Runs one egui frame with the overlay content. `build_ui` draws
    /// the overlay and returns its result. Texture updates are applied
    /// right away, so a skipped `paint` drops no data. Call `paint`
    /// afterwards in the same frame.
    pub fn run<R>(
        &mut self,
        window: &winit::window::Window,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width_px: u32,
        height_px: u32,
        mut build_ui: impl FnMut(&egui::Context) -> R,
    ) -> R {
        let input = self.state.take_egui_input(window);
        self.pixels_per_point = egui_winit::pixels_per_point(&self.ctx, window);
        let mut result = None;
        // `run_pass` hands the closure the context, so the closure
        // can add panels through `ctx.root_ui`.
        let mut output = self.ctx.run_pass(input, |ctx| {
            result = Some(build_ui(ctx));
        });
        self.state
            .handle_platform_output(window, output.platform_output.clone());
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                self.renderer.update_texture(device, queue, *id, delta);
            }
        }
        let free: Vec<_> = output.textures_delta.free.iter().copied().collect();
        // The deltas are applied now. Mark them handled; epaint
        // panics when a delta is dropped unapplied.
        output.textures_delta.clear();
        let prims = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        self.prepared = Some(Prepared {
            prims,
            free,
            screen: ScreenDescriptor {
                size_in_pixels: [width_px, height_px],
                pixels_per_point: self.pixels_per_point,
            },
        });
        result.expect("ctx.run_pass always calls the closure")
    }

    /// Draws the last prepared frame on the surface texture. Does
    /// nothing when no frame was prepared (the overlay was not
    /// visible).
    pub fn paint(&mut self, paint: &mut PaintContext<'_>) {
        let Some(prepared) = self.prepared.take() else {
            return;
        };
        let extra = self.renderer.update_buffers(
            paint.device,
            paint.queue,
            paint.encoder,
            &prepared.prims,
            &prepared.screen,
        );
        {
            let pass = paint
                .encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("poocha egui pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: paint.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
            self.renderer.render(
                &mut pass.forget_lifetime(),
                &prepared.prims,
                &prepared.screen,
            );
        }
        // egui returns extra command buffers from paint callbacks.
        // poocha has no callbacks, so the list is empty in practice.
        let _ = extra;
        for id in &prepared.free {
            self.renderer.free_texture(id);
        }
    }
}
