//! A rack of the design as the racks in 3D build it, seen from the corner of the room:
//! its frame, the faces of its gear with their ports and lights, and its cables.

use std::collections::HashMap;

use nexmap_art::{
    LedKind, Pt, Rgb,
    solid::{V3, project},
};
use nexmap_model::{Document, Id, PortRef};
use nexmap_rack::{
    faceplate::{Light, Material},
    solid::{Art, Block, Face, Line, Room, Stuff, Thing, V3 as Mm, v3},
};

use crate::page::{Edge, Part, Shape, Solid, Tone, stroke};

/// Where a rack stands, and how large it is drawn.
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    /// Its low corner at the back, on the left.
    pub at: V3,
    /// Centimetres of the picture to a real one.
    pub scale: f32,
    /// The same for its depth, which says little and hides much.
    pub deep: f32,
}

/// A rack in its place.
pub struct Placed {
    pub solid: Solid,
    /// Every port of its gear, in the room.
    pub ports: HashMap<PortRef, V3>,
    /// Where the name of each unit goes on its front: low left, low right, high left.
    pub plates: Vec<(Id, [Pt; 3])>,
    /// The faces of its units, for pointing at them: low left, then across and up.
    pub units: Vec<(Id, V3, V3)>,
}

fn rgb(text: &str) -> Option<Rgb> {
    let v = u32::from_str_radix(text.trim().strip_prefix('#')?, 16).ok()?;
    (text.trim().len() == 7).then_some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// Draws the rack at `index`. `owner` gives each unit its place in the simulation, and `fine`
/// draws ports and slots that only show close up.
pub fn rack(
    document: &Document,
    room: &Room,
    index: usize,
    stand: Stand,
    fine: bool,
    owner: &dyn Fn(&Id) -> u16,
) -> Option<Placed> {
    let own = room.racks.get(index)?;
    let base = own.own;
    let k = stand.scale * 0.1;
    let d = stand.deep * 0.1;
    let to = |p: Mm| -> V3 {
        [
            stand.at[0] + (p.x - base.min.x) * k,
            stand.at[1] + (p.z - base.min.z) * d,
            stand.at[2] + (p.y - base.min.y) * k,
        ]
    };
    let flat = |points: &[Mm]| -> Vec<Pt> { points.iter().map(|p| project(to(*p))).collect() };
    let mut shapes: Vec<Shape> = Vec::new();
    let unit_owner = |unit: u32| room.units.get(unit as usize).map_or(u16::MAX, |u| owner(&u.id));
    // From far enough away, a corner of the room sees like this drawing does. Depth is
    // drawn shorter, so the eye is lower on that axis by as much.
    let far = 1e6;
    let eye = v3(far, far, far * stand.scale / stand.deep);
    own.order.back_to_front(eye, &mut |thing| match thing {
        Thing::Block(b) => block(b, &mut shapes, &flat, &unit_owner),
        Thing::Sheet(s) if s.positive => match &s.art {
            Art::Faces(faces) => {
                for face in faces.iter().filter_map(|f| room.faces.get(*f as usize)) {
                    // Lights at the back cannot be seen from here.
                    if face.across.x > 0. {
                        lay(face, fine, unit_owner(face.unit), &mut shapes, &flat);
                    }
                }
            }
            Art::Holes { units } if fine => {
                let (lo, hi) = (s.area.min, s.area.max);
                let each = (hi.y - lo.y) / (*units as f32 * 3.).max(1.);
                let mid = (lo.x + hi.x) / 2.;
                for i in 0..units * 3 {
                    let y = lo.y + (i as f32 + 0.5) * each;
                    let hole = [
                        v3(mid - 3., y - 3., hi.z),
                        v3(mid + 3., y - 3., hi.z),
                        v3(mid + 3., y + 3., hi.z),
                        v3(mid - 3., y + 3., hi.z),
                    ];
                    shapes.push(Shape::new(flat(&hole), Tone::Plate(Material::Recess)));
                }
            }
            _ => {}
        },
        Thing::Sheet(_) => {}
        Thing::Cords(lines) => cords(room, lines, &mut shapes, &|p| project(to(p)), k, fine),
    });
    let gear = room.units.get(own.units.start as usize..own.units.end as usize).unwrap_or_default();
    let every = gear.iter().filter_map(|u| document.devices.get(u.id.as_str())).flat_map(|d| {
        d.interfaces.iter().map(|i| PortRef { device_id: d.id.clone(), iface_id: i.id.clone() })
    });
    let ports = every
        .filter_map(|port| {
            let place = room.port(document, &port).filter(|p| p.out > 0.)?;
            Some((port, to(place.at)))
        })
        .collect();
    let units = gear
        .iter()
        .map(|u| {
            let (lo, hi) = (u.body.min, u.body.max);
            (u.id.clone(), to(v3(lo.x, lo.y, 0.)), to(v3(hi.x, hi.y, 0.)))
        })
        .collect();
    let plates = gear
        .iter()
        .filter_map(|u| {
            let face =
                u.faces.iter().filter_map(|f| room.faces.get(*f as usize)).find(|f| f.across.x > 0.)?;
            let r = face.drawing.label?;
            let (x, y, w, h) = (r.x as f32, r.y as f32, r.width as f32, r.height as f32);
            let at = |x: f32, y: f32| project(to(face.at(x, y)));
            Some((u.id.clone(), [at(x, y + h), at(x + w, y + h), at(x, y)]))
        })
        .collect();
    let front = v3(base.max.x, base.max.y, base.max.z);
    Some(Placed { solid: Solid { shapes, lo: stand.at, hi: to(front) }, ports, plates, units })
}

type Flat<'a> = dyn Fn(&[Mm]) -> Vec<Pt> + 'a;

fn block(b: &Block, out: &mut Vec<Shape>, flat: &Flat, owner: &dyn Fn(u32) -> u16) {
    let (lo, hi) = (b.bounds.min, b.bounds.max);
    let tone = match b.stuff {
        // Its sides and doors are off, so that one can see in.
        Stuff::Panel | Stuff::Door => return,
        Stuff::Frame => Tone::Wall,
        Stuff::Post | Stuff::Tray => Tone::Plate(Material::Steel),
        Stuff::Gear => Tone::Cloth,
        Stuff::Ring => Tone::Plate(Material::Plastic),
    };
    let edge = match b.stuff {
        Stuff::Frame => Edge::Hair,
        Stuff::Gear => Edge::Fine,
        _ => Edge::Faint,
    };
    let owner = b.units.map_or(u16::MAX, |(first, _)| owner(first));
    // Right, front, then top: the three that can be seen.
    let faces = [
        (1, 0.15, [v3(hi.x, lo.y, hi.z), v3(hi.x, lo.y, lo.z), v3(hi.x, hi.y, lo.z), v3(hi.x, hi.y, hi.z)]),
        (5, 0.5, [v3(lo.x, lo.y, hi.z), v3(hi.x, lo.y, hi.z), v3(hi.x, hi.y, hi.z), v3(lo.x, hi.y, hi.z)]),
        (3, 0.95, [v3(lo.x, hi.y, hi.z), v3(hi.x, hi.y, hi.z), v3(hi.x, hi.y, lo.z), v3(lo.x, hi.y, lo.z)]),
    ];
    for (face, light, corners) in faces {
        if b.faces & (1 << face) != 0 {
            let mut shape = Shape::new(flat(&corners), tone).shade(light).edge(edge);
            shape.owner = owner;
            out.push(shape);
        }
    }
}

fn lay(face: &Face, fine: bool, owner: u16, out: &mut Vec<Shape>, flat: &Flat) {
    let art = &face.drawing;
    let pane = |x: f32, y: f32, w: f32, h: f32| {
        flat(&[face.at(x, y), face.at(x + w, y), face.at(x + w, y + h), face.at(x, y + h)])
    };
    let mut push = |mut shape: Shape| {
        shape.owner = owner;
        out.push(shape);
    };
    for layer in if fine { &art.full } else { &art.mid } {
        for &[x, y, w, h, r] in &layer.shapes {
            if !fine && w.min(h) < 2.2 {
                continue;
            }
            let round = r >= w.min(h) * 0.42 && (w - h).abs() < w * 0.2;
            let points = if round {
                let ring: Vec<Mm> = (0..14)
                    .map(|i| {
                        let a = i as f32 / 14. * std::f32::consts::TAU;
                        face.at(x + w / 2. + a.cos() * w / 2., y + h / 2. + a.sin() * h / 2.)
                    })
                    .collect();
                flat(&ring)
            } else {
                pane(x, y, w, h)
            };
            let shape = Shape::new(points, Tone::Plate(layer.material));
            push(if layer.material == Material::ScreenInk { shape.part(Part::Picture) } else { shape });
        }
    }
    for (i, (led, lit)) in art.leds.iter().zip(&face.lit).enumerate() {
        let r = led.rect;
        // Large enough to be seen from the door.
        let grow = if fine { 0.4 } else { 1.6 };
        let (x, y, w, h) =
            (r.x as f32 - grow, r.y as f32 - grow, r.width as f32 + grow * 2., r.height as f32 + grow * 2.);
        let kind = match led.light {
            _ if !lit => {
                push(Shape::new(pane(x, y, w, h), Tone::Plate(Material::Screw)));
                continue;
            }
            Light::Power | Light::Status => LedKind::Power,
            Light::Link(_) => LedKind::Link,
            Light::Drive => LedKind::Activity,
        };
        push(Shape::new(pane(x, y, w, h), Tone::Good).part(Part::Lamp(kind, i as u16)));
    }
    if fine {
        for (i, (port, _)) in art.ports.iter().zip(&face.used).enumerate().filter(|(_, (_, used))| **used) {
            let r = port.rect;
            let (x, w) = ((r.x + r.width * 0.3) as f32, (r.width * 0.4) as f32);
            let light = pane(x, (r.y + r.height - 2.) as f32, w, 1.7);
            push(Shape::new(light, Tone::Good).part(Part::Lamp(LedKind::Activity, 40 + i as u16)));
        }
    }
    push(Shape::new(pane(0., 0., art.width, art.height), Tone::Page).hollow().edge(Edge::Fine));
}

fn cords(room: &Room, lines: &[Line], out: &mut Vec<Shape>, at: &dyn Fn(Mm) -> Pt, k: f32, fine: bool) {
    let of = |line: &Line| room.cords.get(line.cord as usize).and_then(|c| rgb(&c.colour));
    for wide in [true, false] {
        for line in lines {
            let Some(colour) = of(line) else { continue };
            let points: Vec<Pt> = line.points.iter().map(|p| at(*p)).collect();
            let width = line.radius * k * if fine { 1.45 } else { 2.3 } * if wide { 1. } else { 0.62 };
            let shade = if wide { -0.35 } else { 0. };
            out.push(Shape::new(stroke(&points, |_| width), Tone::Own(colour)).shade(shade));
        }
    }
}
