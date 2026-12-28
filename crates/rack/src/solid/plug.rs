//! The plugs at the ends of cables, as small solids that stand straight out of their sockets.
//!
//! Each is a few slabs one after the other along its axis: a box with its corners cut off,
//! or with so much cut off that it is as good as round. No slab is wider than the socket,
//! so a plug never reaches over the port beside it.

use std::sync::Arc;

use nexmap_engine::fit::cable::Family;
use nexmap_model::Rect;

use crate::{
    cable_look::{Plug as Look, form},
    faceplate::{Port, Socket},
};

/// What a slab is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skin {
    /// Clear plastic, tinted by the cable.
    Clear,
    Metal,
    /// Plastic in the cable's colour.
    Body,
    /// The sleeve the cable comes out of, a shade darker.
    Boot,
}

/// One end of a slab: how far out it is, half its width and height, and how much is cut off
/// each corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    pub out: f32,
    pub half: (f32, f32),
    pub cut: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slab {
    pub from: End,
    pub to: End,
    pub skin: Skin,
    /// Where its axis is, from the middle of the socket: to the right and up.
    pub at: (f32, f32),
    /// A latch or a tab, which lies along one side of all the others.
    pub aside: bool,
    /// Too small to be missed from a few steps back.
    pub fine: bool,
}

/// The plug in one socket.
#[derive(Clone, Debug, PartialEq)]
pub struct Plug {
    pub slabs: Arc<[Slab]>,
    /// The same with less to it, for where its parts do not show: from its first end to where
    /// it gets narrower, and from there to its last.
    pub outline: [End; 3],
    /// From the socket to where the cable comes out.
    pub long: f32,
    /// Half the thickness of the cable that comes out of it.
    pub cable: f32,
    /// Half its smaller side, for when it is too far away to be more than a line.
    pub reach: f32,
    /// Half its larger side.
    pub wide: f32,
}

/// A socket, as far as the plug in it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    pub socket: Socket,
    pub width: f32,
    pub height: f32,
    /// 1 when the latch is on the upper side, where a finger can reach it, and -1 when it is
    /// on the lower.
    pub latch: f32,
}

impl Seat {
    pub fn of(port: &Port) -> Self {
        Self {
            socket: port.socket,
            width: port.rect.width as f32,
            height: port.rect.height as f32,
            latch: if port.latch_up { 1. } else { -1. },
        }
    }
}

/// A part of a plug as it is seen from straight in front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Front {
    /// Where it is, from the middle of the socket.
    pub rect: Rect,
    /// How round its corners are.
    pub radius: f64,
    pub skin: Skin,
}

fn end(out: f32, half: (f32, f32), cut: f32) -> End {
    End { out, half, cut }
}

/// An end that is round, or as near to it as eight corners get.
fn round(out: f32, r: f32) -> End {
    end(out, (r, r), r * 0.586)
}

fn slab(from: End, to: End, skin: Skin) -> Slab {
    Slab { from, to, skin, at: (0., 0.), aside: false, fine: false }
}

/// A slab of one size all along.
fn even(out: (f32, f32), half: (f32, f32), cut: f32, skin: Skin) -> Slab {
    slab(end(out.0, half, cut), end(out.1, half, cut), skin)
}

impl Plug {
    /// The plug of a kind of cable, whose thickness is given as half of it.
    pub fn new(family: Family, seat: &Seat, cable: f32) -> Self {
        let (w, h) = (seat.width / 2., seat.height / 2.);
        // The sleeve is a little thicker than the cable, where the socket has room for it.
        let sleeve = (cable * 1.24).min(w.min(h));
        let up = seat.latch;
        let mut slabs = match form(family).plug {
            Look::Latch => {
                let (a, b) = (if family == Family::Phone { 4.6 } else { 5.5f32 }.min(w * 0.84), h * 0.68);
                let low = -up * h * 0.06;
                let lever = Slab {
                    at: (0., low + up * (b + 0.75)),
                    aside: true,
                    fine: true,
                    ..even((0., 12.5), (a * 0.5, 0.65), 0.2, Skin::Clear)
                };
                let nose = Slab { at: (0., low), ..even((0., 6.5), (a, b), 0.5, Skin::Clear) };
                let grip = Slab { at: (0., low), ..even((6.5, 11.), (a * 0.93, b * 0.94), 1.1, Skin::Boot) };
                let neck = slab(end(11., (a * 0.93, b * 0.94), 1.1), round(21., sleeve), Skin::Boot);
                vec![nose, grip, neck, lever]
            }
            Look::Twin => {
                let (a, b) = (2.3f32.min(w * 0.36), 2.9f32.min(h * 0.7));
                let one = |x: f32| Slab { at: (x, 0.), ..even((0., 9.), (a, b), 0.35, Skin::Clear) };
                let apart = (w * 0.46).min(3.12);
                let clip = Slab {
                    at: (0., up * (b + 0.6)),
                    aside: true,
                    fine: true,
                    ..even((3., 14.), (apart, 0.55), 0.2, Skin::Clear)
                };
                let wide = (apart + a + 0.35).min(w);
                vec![
                    one(-apart),
                    one(apart),
                    even((9., 16.), (wide, b + 0.25), 0.9, Skin::Boot),
                    slab(end(16., (wide * 0.7, b), 1.2), round(26., sleeve), Skin::Boot),
                    clip,
                ]
            }
            Look::Metal if seat.socket == Socket::Usb => {
                let (a, b) = (w * 0.94, h * 0.92);
                vec![
                    even((0., 4.), (a * 0.92, b * 0.8), 0.2, Skin::Metal),
                    even((4., 17.), (a, b), 0.8, Skin::Body),
                    slab(end(17., (a * 0.8, b), 1.), round(23., sleeve), Skin::Boot),
                ]
            }
            Look::Metal | Look::Flat => {
                let (a, b) = (w * 0.93, h * 0.82);
                let tab = Slab {
                    at: (0., up * (b + 0.45)),
                    aside: true,
                    fine: true,
                    ..even((8., 36.), (a * 0.42, 0.45), 0.2, Skin::Body)
                };
                vec![
                    even((0., 11.), (a, b), 0.4, Skin::Metal),
                    even((11., 18.), (a * 0.9, b * 0.94), 1., Skin::Body),
                    slab(end(18., (a * 0.9, b * 0.94), 1.), round(28., sleeve), Skin::Boot),
                    tab,
                ]
            }
            Look::Block => {
                let (a, b) = (w * 0.78, h * 0.74);
                let ring = |at: f32| Slab {
                    fine: true,
                    ..slab(round(at, sleeve * 1.12), round(at + 1.9, sleeve * 1.1), Skin::Body)
                };
                vec![
                    even((0., 15.), (a, b), 1.8, Skin::Body),
                    slab(end(15., (a, b), 1.8), round(21., sleeve * 1.25), Skin::Body),
                    slab(round(21., sleeve * 1.12), round(33., sleeve), Skin::Boot),
                    ring(23.),
                    ring(26.4),
                    ring(29.8),
                ]
            }
            Look::Round => {
                let r = w.min(h) * 0.86;
                vec![
                    slab(round(0., r), round(8., r), Skin::Metal),
                    slab(round(8., r * 0.78), round(12., r * 0.78), Skin::Metal),
                    slab(round(12., (r * 0.8).max(sleeve)), round(23., sleeve), Skin::Boot),
                ]
            }
            Look::Plain => {
                let (a, b) = (w * 0.76, h * 0.72);
                vec![
                    even((0., 11.), (a, b), 0.8, Skin::Body),
                    slab(end(11., (a * 0.92, b * 0.92), 1.), round(20., sleeve), Skin::Boot),
                ]
            }
        };
        // In a socket that is smaller than the plug is made for it is all smaller, and a latch
        // lies closer.
        for s in &mut slabs {
            for e in [&mut s.from, &mut s.to] {
                e.half = (e.half.0.min(w - s.at.0.abs()), e.half.1.min(h));
                e.cut = e.cut.min(e.half.0).min(e.half.1);
            }
            let room = (h - s.from.half.1.max(s.to.half.1)).max(0.);
            s.at.1 = s.at.1.clamp(-room, room);
        }
        let trunk = || slabs.iter().filter(|s| !s.aside);
        let reach = |side: fn(&Slab) -> f32| trunk().map(side).fold(0., f32::max);
        let wide = (reach(|s| s.at.0.abs() + s.from.half.0), reach(|s| s.from.half.1));
        let plain = || trunk().filter(|s| !s.fine);
        let last = plain().next_back().map_or(end(0., wide, 0.), |s| s.to);
        let narrows = plain().find(|s| s.to.half.0 < s.from.half.0 * 0.9).map_or(last.out, |s| s.from.out);
        let outline = [end(0., wide, 0.4), end(narrows, wide, 0.4), last];
        Self {
            long: trunk().map(|s| s.to.out).fold(0., f32::max),
            reach: reach(|s| s.from.half.0.min(s.from.half.1)),
            cable,
            outline,
            wide: wide.0.max(wide.1),
            slabs: slabs.into(),
        }
    }

    /// The same plug from straight in front, from back to front.
    pub fn front(&self) -> Vec<Front> {
        let part = |s: &Slab, e: &End| {
            let ((x, y), (w, h)) = (s.at, e.half);
            let [x, y, w, h] = [x, y, w, h].map(f64::from);
            // Something with this much cut off its corners is meant to be round.
            let round = f64::from(e.cut) > w.min(h) * 0.58;
            Front {
                rect: Rect { x: x - w, y: -y - h, width: 2. * w, height: 2. * h },
                radius: if round { w.min(h) } else { f64::from(e.cut) },
                skin: s.skin,
            }
        };
        let (aside, trunk): (Vec<&Slab>, Vec<&Slab>) =
            self.slabs.iter().filter(|s| s.aside || !s.fine).partition(|s| s.aside);
        let last = trunk.last().map(|s| part(s, &s.to));
        let all = aside.into_iter().chain(trunk).map(|s| part(s, &s.from)).chain(last);
        let mut out: Vec<Front> = Vec::new();
        for front in all {
            // One that starts as wide as the last ends is no more to be seen.
            if out.last().is_none_or(|last| last.rect != front.rect || last.skin != front.skin) {
                out.push(front);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEATS: [(Socket, f32, f32); 9] = [
        (Socket::Copper, 13.2, 11.6),
        (Socket::Keystone, 14.6, 14.6),
        (Socket::Cage, 14.2, 10.),
        (Socket::WideCage, 19., 10.2),
        (Socket::Fibre, 13.4, 10.),
        (Socket::Coax, 14.5, 14.5),
        (Socket::C14, 27., 19.8),
        (Socket::Stack, 27., 9.),
        (Socket::Usb, 13.1, 5.8),
    ];

    #[test]
    fn no_plug_is_wider_than_its_socket_whichever_cable_is_in_it() {
        for family in Family::ALL {
            for (socket, width, height) in SEATS {
                for latch in [-1., 1.] {
                    let seat = Seat { socket, width, height, latch };
                    let plug = Plug::new(family, &seat, height.min(width) * 0.4);
                    assert!(plug.long > 15. && plug.long < 40.);
                    for slab in plug.slabs.iter() {
                        assert!(slab.from.out < slab.to.out);
                        for e in [slab.from, slab.to] {
                            let what = format!("{family:?} in {socket:?}: {slab:?}");
                            assert!(slab.at.0.abs() + e.half.0 <= width / 2. + 1e-3, "{what}");
                            assert!(slab.at.1.abs() + e.half.1 <= height / 2. + 1e-3, "{what}");
                            assert!(e.cut >= 0. && e.cut <= e.half.0.min(e.half.1), "{what}");
                        }
                    }
                }
            }
        }
    }

    /// From in front as from the side it stays in its socket, and the cable comes out last.
    #[test]
    fn a_plug_from_in_front_covers_no_more_than_its_socket() {
        for family in Family::ALL {
            for (socket, width, height) in SEATS {
                let seat = Seat { socket, width, height, latch: 1. };
                let front = Plug::new(family, &seat, 2.).front();
                assert!(front.len() > 1, "{family:?}");
                for part in &front {
                    let r = part.rect;
                    assert!(
                        r.width > 0. && r.height > 0. && part.radius <= r.width.min(r.height) / 2. + 1e-6
                    );
                    assert!(r.x.abs().max((r.x + r.width).abs()) <= f64::from(width) / 2. + 1e-3);
                    assert!(r.y.abs().max((r.y + r.height).abs()) <= f64::from(height) / 2. + 1e-3);
                }
                let last = front.last().unwrap().rect;
                assert!(last.contains(nexmap_model::Point::default()));
            }
        }
        // The latch is where it is up in the room, and so high in the drawing.
        let seat = Seat { socket: Socket::Copper, width: 13.2, height: 11.6, latch: 1. };
        assert!(Plug::new(Family::Copper, &seat, 2.).front()[0].rect.y < -4.);
    }

    /// One slab begins where another ends, from the socket to where the cable comes out.
    #[test]
    fn a_plug_has_no_gaps() {
        for family in Family::ALL {
            let seat = Seat { socket: Socket::Copper, width: 13.2, height: 11.6, latch: -1. };
            let plug = Plug::new(family, &seat, 3.);
            let mut out = 0f32;
            for slab in plug.slabs.iter().filter(|s| !s.aside) {
                assert!(slab.from.out <= out, "{family:?}: {slab:?}");
                out = out.max(slab.to.out);
            }
            assert_eq!(out, plug.long);
        }
    }
}
