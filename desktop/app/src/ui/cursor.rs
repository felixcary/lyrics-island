//! Island pointer shapes: an open hand over the pill, a closed hand while it moves, vertical arrows on the edge that
//! resizes it, a pointing hand over the expanded card's controls. Windows has no hand cursors (winit maps Grab and Grabbing to the move arrows), so they are drawn here.

use winit::event_loop::ActiveEventLoop;
use winit::window::{Cursor, CursorIcon, Window};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Default,
    Grab,
    Grabbing,
    Resize,
    /// Over a control of the expanded card: its only hover feedback.
    Click,
}

pub struct Cursors {
    current: Pointer,
    /// Open and closed hand.
    #[cfg(windows)]
    hands: Option<[Cursor; 2]>,
}

impl Cursors {
    #[cfg_attr(not(windows), allow(unused_variables))]
    pub fn new(el: &ActiveEventLoop, scale: f64) -> Self {
        #[cfg(windows)]
        let hands = {
            use winit::window::CustomCursor;
            let side = ((32.0 * scale).round() as u32).clamp(32, 128);
            let make = |closed| {
                let pm = hand(closed, side)?;
                let rgba: Vec<u8> = pm
                    .pixels()
                    .iter()
                    .flat_map(|p| {
                        let c = p.demultiply();
                        [c.red(), c.green(), c.blue(), c.alpha()]
                    })
                    .collect();
                let hot = (side / 2) as u16;
                let src = CustomCursor::from_rgba(rgba, side as u16, side as u16, hot, hot).ok()?;
                Some(Cursor::Custom(el.create_custom_cursor(src)))
            };
            make(false).zip(make(true)).map(|(open, closed)| [open, closed])
        };
        Self {
            current: Pointer::Default,
            #[cfg(windows)]
            hands,
        }
    }

    pub fn set(&mut self, window: &Window, p: Pointer) {
        if p == self.current {
            return;
        }
        self.current = p;
        let icon = match p {
            Pointer::Default => CursorIcon::Default,
            Pointer::Resize => CursorIcon::NsResize,
            Pointer::Grab => CursorIcon::Grab,
            Pointer::Grabbing => CursorIcon::Grabbing,
            Pointer::Click => CursorIcon::Pointer,
        };
        #[cfg(windows)]
        if let (Some(h), Pointer::Grab | Pointer::Grabbing) = (&self.hands, p) {
            window.set_cursor(h[usize::from(p == Pointer::Grabbing)].clone());
            return;
        }
        window.set_cursor(Cursor::Icon(icon));
    }
}

/// A `side`-px white hand with a black outline, hotspot at its center: fingers spread, or curled into a fist.
#[cfg(any(windows, test))]
fn hand(closed: bool, side: u32) -> Option<tiny_skia::Pixmap> {
    use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

    // Drawn on a 32-unit grid.
    const FINGER_X: [f32; 4] = [9.2, 12.8, 16.4, 20.0];
    const FINGER_W: f32 = 3.6;
    let (tops, finger_end, palm_y, thumb) = if closed {
        ([11.5, 11.0, 11.0, 12.0], 17.0, 13.5, ((7.5, 15.5), (10.5, 19.0)))
    } else {
        ([7.0, 5.0, 5.5, 8.0], 19.0, 14.5, ((5.8, 15.2), (10.5, 21.5)))
    };
    let mut parts = vec![super::rrect(9.2, palm_y, 14.4, 13.5, 5.0)?];
    for (x, top) in FINGER_X.into_iter().zip(tops) {
        parts.push(super::rrect(x, top, FINGER_W, finger_end - top, FINGER_W / 2.0)?);
    }
    let mut pb = PathBuilder::new();
    pb.move_to(thumb.0 .0, thumb.0 .1);
    pb.line_to(thumb.1 .0, thumb.1 .1);
    let thumb = pb.finish()?;

    let mut pm = Pixmap::new(side, side)?;
    let ts = Transform::from_scale(side as f32 / 32.0, side as f32 / 32.0);
    let paint = |v: u8| {
        let mut p = Paint::default();
        p.set_color_rgba8(v, v, v, 255);
        p
    };
    let (black, white) = (paint(0), paint(255));
    let line = |width: f32| Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
    // Outline everything first and fill on top, so only the silhouette keeps a border.
    for p in &parts {
        pm.stroke_path(p, &black, &line(2.2), ts, None);
    }
    pm.stroke_path(&thumb, &black, &line(FINGER_W + 2.2), ts, None);
    for p in &parts {
        pm.fill_path(p, &white, FillRule::Winding, ts, None);
    }
    pm.stroke_path(&thumb, &white, &line(FINGER_W), ts, None);
    for i in 1..FINGER_X.len() {
        let mut pb = PathBuilder::new();
        pb.move_to(FINGER_X[i], tops[i - 1].max(tops[i]) + FINGER_W / 2.0);
        pb.line_to(FINGER_X[i], palm_y + 1.0);
        if let Some(sep) = pb.finish() {
            pm.stroke_path(&sep, &black, &line(0.9), ts, None);
        }
    }
    Some(pm)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_are_outlined_white_with_a_clear_background() {
        for closed in [false, true] {
            for side in [32, 48] {
                let pm = hand(closed, side).unwrap();
                let px = |x: u32, y: u32| pm.pixel(x, y).unwrap().demultiply();
                assert_eq!(px(0, 0).alpha(), 0, "corner stays transparent");
                let c = px(side / 2, side * 20 / 32);
                assert_eq!((c.red(), c.alpha()), (255, 255), "palm is opaque white");
                let opaque = pm.pixels().iter().filter(|p| p.alpha() == 255).count();
                assert!(opaque > (side * side / 5) as usize, "the hand fills a good part of the cursor");
            }
        }
    }
}
