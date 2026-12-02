//! Renderer boundary types.
//!
//! A concrete backend (for example wgpu or a platform-specific GLES path)
//! is deliberately not selected until it passes Android ARMv7 build and
//! real-device driver tests.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameSize {
    pub width: u32,
    pub height: u32,
}

impl FrameSize {
    pub const fn is_valid(self) -> bool {
        self.width > 0 && self.height > 0
    }
}

/// Minimal renderer contract for the first engine prototype.
pub trait Renderer {
    type Error;

    fn resize(&mut self, size: FrameSize) -> Result<(), Self::Error>;
    fn render_frame(&mut self) -> Result<(), Self::Error>;
}
