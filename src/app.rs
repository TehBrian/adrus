use std::sync::Arc;
use std::time::Instant;

use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::dpi::PhysicalPosition;
use winit::window::{CursorGrabMode, Fullscreen, Window, WindowId};

use crate::player::{camera::FpsCamera, controller::PlayerController};
use crate::portal::PortalPair;
use crate::renderer::context::WgpuContext;
use crate::renderer::Renderer;
use crate::world::World;

pub async fn run() {
    let event_loop = EventLoop::new().unwrap();
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::default();
    event_loop.run_app(&mut app).unwrap();
}

#[derive(Default)]
pub struct App {
    state: Option<GameState>,
}

pub struct GameState {
    window: Arc<Window>,
    ctx: WgpuContext,
    renderer: Renderer,
    world: World,
    camera: FpsCamera,
    controller: PlayerController,
    portal_pair: PortalPair,
    last_frame: Instant,
    mouse_captured: bool,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }

        let window = Arc::new(
            event_loop
                .create_window(
                    winit::window::Window::default_attributes()
                        .with_title("adrus")
                        .with_inner_size(winit::dpi::LogicalSize::new(1280u32, 720u32)),
                )
                .unwrap(),
        );

        let ctx = pollster::block_on(WgpuContext::new(window.clone()));
        let renderer = Renderer::new(&ctx);
        let world = World::new();
        let camera = FpsCamera::new(glam::Vec3::new(8.0, 66.0, 8.0));
        let controller = PlayerController::new();
        let portal_pair = PortalPair::default();

        let mut state = GameState {
            window,
            ctx,
            renderer,
            world,
            camera,
            controller,
            portal_pair,
            last_frame: Instant::now(),
            mouse_captured: false,
        };

        state.mouse_captured = true;
        capture_cursor(&state.window);

        self.state = Some(state);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(state) = &mut self.state else { return };

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),

            WindowEvent::Resized(size) => {
                state.ctx.resize(size.width, size.height);
                state.renderer.resize(&state.ctx);
            }

            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Pressed,
                ..
            } => {
                if !state.mouse_captured {
                    state.mouse_captured = true;
                    capture_cursor(&state.window);
                } else {
                    handle_break(state);
                }
            }

            WindowEvent::MouseInput {
                button: MouseButton::Right,
                state: ElementState::Pressed,
                ..
            } => {
                if state.mouse_captured {
                    handle_place(state);
                }
            }

            WindowEvent::KeyboardInput { event, .. } => {
                let pressed = event.state.is_pressed();
                if let PhysicalKey::Code(code) = event.physical_key {
                    match code {
                        KeyCode::Escape => {
                            if state.mouse_captured {
                                state.mouse_captured = false;
                                let _ = state.window.set_cursor_grab(CursorGrabMode::None);
                                state.window.set_cursor_visible(true);
                            } else {
                                event_loop.exit();
                            }
                        }
                        KeyCode::F11 if pressed => {
                            if state.window.fullscreen().is_some() {
                                state.window.set_fullscreen(None);
                            } else {
                                state.window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                            }
                        }
                        _ => state.controller.key_event(code, pressed),
                    }
                }
            }

            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = now.duration_since(state.last_frame).as_secs_f32().min(0.05);
                state.last_frame = now;

                // Tick player
                state.controller.tick(
                    &mut state.camera,
                    &mut state.world,
                    &mut state.portal_pair,
                    dt,
                );

                // Upload meshes for dirty chunks and pending portals
                state.world.flush_dirty(&state.ctx.device, &state.ctx.queue);
                state.portal_pair.flush(&state.ctx.device);

                // Render
                state.renderer.render(
                    &state.ctx,
                    &state.world,
                    &state.camera,
                    &state.portal_pair,
                    state.controller.hotbar_slot(),
                    dt,
                );

                state.window.request_redraw();
            }

            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        let Some(state) = &mut self.state else { return };
        if !state.mouse_captured {
            return;
        }
        if let DeviceEvent::MouseMotion { delta } = event {
            state
                .controller
                .mouse_move(delta.0 as f32, delta.1 as f32);
        }
    }

    fn about_to_wait(&mut self, _: &ActiveEventLoop) {
        if let Some(state) = &self.state {
            state.window.request_redraw();
        }
    }
}

fn capture_cursor(window: &Window) {
    let size = window.inner_size();
    let center = PhysicalPosition::new(size.width / 2, size.height / 2);
    let _ = window.set_cursor_position(center);
    let _ = window.set_cursor_grab(CursorGrabMode::Locked);
    window.set_cursor_visible(false);
}

fn handle_break(state: &mut GameState) {
    let ray = state.camera.ray();
    if let Some((pos, _face)) = state.world.raycast(ray, 6.0) {
        state.world.set_block(pos, crate::world::block::BlockType::Air);
    }
}

fn handle_place(state: &mut GameState) {
    let ray = state.camera.ray();
    let hotbar = state.controller.hotbar_slot();

    if hotbar == 0 {
        // Portal A
        if let Some((pos, face)) = state.world.raycast(ray, 6.0) {
            state
                .portal_pair
                .place_a(pos, face, &state.world);
        }
    } else if hotbar == 1 {
        // Portal B
        if let Some((pos, face)) = state.world.raycast(ray, 6.0) {
            state
                .portal_pair
                .place_b(pos, face, &state.world);
        }
    } else {
        // Place block
        if let Some((pos, face)) = state.world.raycast(ray, 6.0) {
            let place_pos = face.adjacent(pos);
            if state.world.in_bounds(place_pos) {
                state.world.set_block(place_pos, crate::world::block::BlockType::Stone);
            }
        }
    }
}
