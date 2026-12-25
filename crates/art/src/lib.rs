//! Icons, device models, the NexMap mark and empty-state scenes, all as geometry.
//!
//! Nothing here draws to a screen. An app paints the paths and polygons with
//! its own colours, or uses the SVG functions as they are.
//!
//! * [`Icon`] and [`svg`]: the icon family on a 24px grid
//! * [`Device`], [`Look`] and [`model`]: isometric models at three levels of [`Detail`]
//! * [`mark`], [`mark_trace`] and [`app_icon_svg`]: the logo
//! * [`Scene`]: illustrations for screens with nothing on them

mod device;
mod devices3d;
mod icon;
mod looks;
mod mark;
mod model;
mod path;
mod scene;
mod solid;
mod theme;

pub use device::Device;
pub use icon::{Dot, Glyph, ICON_SIZE, ICON_STROKE, ICON_TINT, Icon, svg, svg_parts};
pub use looks::Look;
pub use mark::{MARK_RADIUS, MARK_SIZE, Mark, MarkNode, app_icon_svg, mark, mark_svg, mark_trace};
pub use model::{Detail, Led, LedKind, Line, Material, Model, Poly, VIEW, model};
pub use path::{Cmd, Path, Pt};
pub use scene::{Role, SCENE_SIZE, Scene, SceneShape, Style, scene_svg};
pub use theme::{Rgb, Theme, hex, model_svg, model_svg_parts};
