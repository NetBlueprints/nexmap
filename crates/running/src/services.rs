//! What runs on a machine, lifted out of it as in an exploded view: a clear shelf over the
//! machine, and on it the app's own model of each service.

use std::collections::HashMap;

use nexmap_art::{
    Detail, Device, Look, Pt,
    solid::{V3, project},
    solid_model,
};

use nexmap_services::{Group, find};

use crate::page::{Edge, Shape, Solid, Tone, Voice, stroke};

/// The thing that stands for a kind of service: its own, or that of its group.
pub fn look_of_kind(kind: Option<&str>, group: Option<&str>) -> Look {
    match kind {
        Some("access-control") => return Device::DoorController.into(),
        Some("mqtt-broker" | "mosquitto" | "emqx" | "rabbitmq" | "nats") => {
            return Device::MessageBroker.into();
        }
        Some("redis" | "valkey" | "memcached") => return Device::Cache.into(),
        Some("video-surveillance" | "frigate" | "unifi-protect") => return Device::VideoRecorder.into(),
        _ => {}
    }
    let group = kind.and_then(find).map(|k| k.group).or_else(|| Group::find(group?));
    let device = match group.unwrap_or(Group::Other) {
        Group::Machines => Device::Vm,
        Group::Containers => Device::Container,
        Group::Network => Device::VpnGateway,
        Group::Names => Device::Dns,
        Group::Web => Device::ApiGateway,
        Group::Identity => Device::Identity,
        Group::Storage | Group::Backup => Device::Storage,
        Group::Media => Device::MediaPlayer,
        Group::Files => Device::ObjectStorage,
        Group::Home => Device::Light,
        Group::Monitoring => Device::Monitoring,
        Group::Databases => Device::ManagedDb,
        Group::Messaging => Device::MailServer,
        Group::Development => Device::Repository,
        Group::Security => Device::SecretStore,
        Group::Voice => Device::PhoneSystem,
        Group::Games => Device::GameConsole,
        Group::Ai => Device::Serverless,
        Group::Office | Group::Other => Device::WebApp,
    };
    device.into()
}

/// One thing on a shelf: what it looks like, how far it works, and whose it is.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub look: Look,
    pub level: f32,
    pub owner: u16,
}

/// How things stand on a shelf.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub across: usize,
    pub deep: usize,
    /// The side of one place.
    pub cell: f32,
}

impl Grid {
    /// Room for so many. More of them stand closer, and the shelf grows only slowly.
    pub fn of(count: usize) -> Self {
        let count = count.max(1);
        let across = ((count as f32 * 1.5).sqrt().ceil() as usize).clamp(1, count);
        let deep = count.div_ceil(across);
        let most = if count <= 6 { 36. } else { (112. + count as f32 * 0.9) / across as f32 };
        Self { across, deep, cell: most.min(36.) }
    }

    pub fn size(self) -> (f32, f32) {
        (self.across as f32 * self.cell + 6., self.deep as f32 * self.cell + 6.)
    }

    /// The middle of a place, from the corner of the shelf.
    pub fn place(self, index: usize) -> (f32, f32) {
        let (x, y) = (index % self.across, index / self.across);
        ((x as f32 + 0.5) * self.cell + 3., (y as f32 + 0.5) * self.cell + 3.)
    }
}

/// Models already drawn, by how wide they are, in tenths of a centimetre.
#[derive(Default)]
pub struct Models(HashMap<(Look, u32, bool), Solid>);

impl Models {
    fn get(&mut self, look: Look, wide: f32, plain: bool) -> &Solid {
        self.0.entry((look, (wide * 10.) as u32, plain)).or_insert_with(|| {
            let detail = if wide > 20. && !plain { Detail::High } else { Detail::Low };
            let drawn = solid_model(look, detail);
            // The wider of its two sides fills the place, and nothing stands too tall.
            let side = |i: usize| drawn.hi[i] - drawn.lo[i];
            let scale = wide / side(0).max(side(1)).max(side(2) * 0.92).max(1.);
            let from = [
                -(drawn.lo[0] + side(0) / 2.) * scale,
                -(drawn.lo[1] + side(1) / 2.) * scale,
                -drawn.lo[2] * scale,
            ];
            Solid::of(drawn, from, scale, Voice::Clear, None).with_screen()
        })
    }
}

/// `plain` is for things so small on the screen that their details would not be seen.
/// The shelf with its low corner at `at`, over a machine whose top has the corners `under`.
pub fn shelf(
    models: &mut Models,
    at: V3,
    under: [V3; 2],
    pieces: &[Piece],
    host: (u16, f32),
    plain: bool,
) -> Vec<Shape> {
    let grid = Grid::of(pieces.len());
    let (w, d) = grid.size();
    let [x, y, z] = at;
    let mut out = Vec::new();
    let owned = |mut s: Shape| {
        s.owner = host.0;
        s
    };
    // The lines an exploded view has, from the machine up to what was taken out of it.
    let [lo, hi] = under;
    // A unit in a rack has others over it, so its things come out at the front on one line.
    let corners = if hi[2] > z + 12. {
        vec![([lo[0], hi[1], (lo[2] + hi[2]) / 2.], [x, y, z])]
    } else {
        vec![
            ([lo[0], hi[1], hi[2]], [x, y + d, z]),
            ([hi[0], hi[1], hi[2]], [x + w, y + d, z]),
            ([hi[0], lo[1], hi[2]], [x + w, y, z]),
        ]
    };
    for (from, to) in corners {
        let (a, b) = (project(from), project(to));
        let long = (b[0] - a[0]).hypot(b[1] - a[1]).max(1.);
        let mut run = 1.5;
        while run < long - 1. {
            let on = |t: f32| [a[0] + (b[0] - a[0]) * t / long, a[1] + (b[1] - a[1]) * t / long];
            out.push(owned(Shape::new(stroke(&[on(run), on((run + 2.6).min(long))], |_| 0.7), Tone::Muted)));
            run += 5.;
        }
    }
    const THIN: f32 = 2.6;
    let pane = |points: [V3; 4]| -> Vec<Pt> { points.iter().map(|p| project(*p)).collect() };
    let top = [[x, y, z + THIN], [x + w, y, z + THIN], [x + w, y + d, z + THIN], [x, y + d, z + THIN]];
    out.push(owned(Shape::new(pane(top), Tone::Art(nexmap_art::Material::BodyTop)).clear(0.78)));
    // The rim is thick glass, and shines with the machine.
    let front = [[x, y + d, z], [x + w, y + d, z], [x + w, y + d, z + THIN], [x, y + d, z + THIN]];
    let side = [[x + w, y + d, z], [x + w, y, z], [x + w, y, z + THIN], [x + w, y + d, z + THIN]];
    out.push(owned(Shape::new(pane(front), Tone::Live)).shade(0.05));
    out.push(owned(Shape::new(pane(side), Tone::Live)).shade(-0.25));
    for face in [top, front, side] {
        out.push(Shape::new(pane(face), Tone::Ink).hollow().edge(Edge::Fine));
    }
    for (i, piece) in pieces.iter().enumerate() {
        let (px, py) = grid.place(i);
        // Its place on the glass stays when it is gone.
        let r = grid.cell * 0.44;
        let ring = nexmap_art::solid::round_rect(x + px - r, y + py - r, r * 2., r * 2., r * 0.35, 6);
        let spot: Vec<Pt> = ring.iter().map(|p| project([p[0], p[1], z + THIN])).collect();
        out.push(Shape::new(spot, Tone::Art(nexmap_art::Material::Body)).clear(0.9).edge(Edge::Fine));
        let sunk = 1. - piece.level;
        let base = project([x + px, y + py, z + THIN - sunk * 3.]);
        let small = 1. - 0.1 * sunk;
        for shape in &models.get(piece.look, grid.cell * 0.66, plain).shapes {
            let mut shape = shape.clone();
            shape.points.iter_mut().for_each(|p| *p = [p[0] * small + base[0], p[1] * small + base[1]]);
            // What works like its machine is painted with it, all of a colour at once.
            shape.owner = if piece.level >= 0.999 && host.1 >= 0.999 { host.0 } else { piece.owner };
            out.push(shape);
        }
    }
    out
}
