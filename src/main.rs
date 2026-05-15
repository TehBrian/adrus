mod app;
mod player;
mod portal;
mod renderer;
mod world;

fn main() {
    env_logger::init();
    pollster::block_on(app::run());
}
