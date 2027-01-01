//! The drawing side of the shell. Containers live in the system compositor, which animates
//! them on its own; what is inside them is painted with Direct2D only when it changes.
pub mod effect;
pub mod finish;
pub mod gfx;
pub mod glass;
pub mod liquid;
pub mod painter;
pub mod parts;
pub mod play;
pub mod reading;
pub mod swell;
pub mod thumbs;
pub mod water;

pub use gfx::{Gfx, Layer};
pub use glass::{Backdrop, Glass, GlassStyle, Shape};
pub use liquid::LiquidOptics;
pub use painter::{Align, Bitmap, Painter, TextStyle};
pub use thumbs::Thumbs;
