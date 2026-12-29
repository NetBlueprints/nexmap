//! What lies beneath the things that float over a drawing.
//!
//! A button over a drawing is for that button alone. The tests put something of the drawing
//! under every such thing, and see that nothing of it hears of the pointer.

use gpui_kit::{App, Context, Pixels, Point};

/// A drawing, as the tests look at it.
pub trait Beneath: Sized {
    /// Whether something that can be pointed at is drawn there.
    fn something_at(&self, at: Point<Pixels>, cx: &App) -> bool;

    /// Whether something of the drawing is framed as what the pointer is on.
    fn is_framing(&self) -> bool;

    /// Slides the drawing.
    fn carry(&mut self, by: Point<Pixels>, cx: &mut Context<Self>);

    /// Where the drawing stands and what is chosen of it, in one line.
    fn stands(&self, cx: &App) -> String;
}
