pub mod compositor;
pub mod cursor_atlas;
pub mod keystroke_hud;
pub mod uniforms;

#[cfg(test)]
mod tests;

pub use compositor::{CompositorError, HeadlessCompositor};
pub use cursor_atlas::{
    build_cursor_atlas_rgba, CursorAtlasData, CURSOR_ATLAS_HEIGHT, CURSOR_ATLAS_TILE_SIZE,
    CURSOR_ATLAS_WIDTH,
};
pub use keystroke_hud::composite_keystroke_hud_rgba;
pub use uniforms::CompositorUniforms;
