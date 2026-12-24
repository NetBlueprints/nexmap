//! Path geometry: the small set of commands every painter understands.

use std::fmt::Write;

/// A point in drawing units.
pub type Pt = [f32; 2];

/// One absolute drawing command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    /// Lift the pen and start again here.
    Move(Pt),
    /// Straight line to a point.
    Line(Pt),
    /// Quadratic curve: control, end.
    Quad(Pt, Pt),
    /// Cubic curve: two controls, end.
    Cubic(Pt, Pt, Pt),
    /// Elliptical arc, with the same meaning as `A` in SVG.
    Arc { radii: Pt, rotation: f32, large: bool, sweep: bool, to: Pt },
    /// Straight line back to the last [`Cmd::Move`].
    Close,
}

/// A run of drawing commands, always absolute.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub cmds: Vec<Cmd>,
}

impl Path {
    /// Reads SVG path data. Returns `None` if any part of it is not understood.
    pub fn parse(d: &str) -> Option<Path> {
        Reader { bytes: d.as_bytes(), at: 0 }.path()
    }

    /// Reads path data written in this crate, where a mistake is caught by the tests.
    pub(crate) fn art(d: &str) -> Path {
        let path = Path::parse(d);
        debug_assert!(path.is_some(), "bad path data: {d}");
        path.unwrap_or_default()
    }

    /// A polyline through the points, closed or left open.
    pub fn polyline(points: &[Pt], closed: bool) -> Path {
        let mut cmds: Vec<Cmd> = points.iter().copied().map(Cmd::Line).collect();
        if let Some(first) = points.first() {
            cmds[0] = Cmd::Move(*first);
            if closed {
                cmds.push(Cmd::Close);
            }
        }
        Path { cmds }
    }

    /// A full circle, as two arcs.
    pub fn circle(center: Pt, r: f32) -> Path {
        let [x, y] = center;
        let arc = |to| Cmd::Arc { radii: [r, r], rotation: 0., large: true, sweep: true, to };
        Path { cmds: vec![Cmd::Move([x - r, y]), arc([x + r, y]), arc([x - r, y]), Cmd::Close] }
    }

    /// The same shape as an SVG `d` attribute.
    pub fn to_svg(&self) -> String {
        let mut out = String::new();
        for cmd in &self.cmds {
            // Writing to a string cannot fail.
            let _ = match *cmd {
                Cmd::Move(p) => write!(out, "M{} {}", num(p[0]), num(p[1])),
                Cmd::Line(p) => write!(out, "L{} {}", num(p[0]), num(p[1])),
                Cmd::Quad(c, p) => write!(out, "Q{} {} {} {}", num(c[0]), num(c[1]), num(p[0]), num(p[1])),
                Cmd::Cubic(a, b, p) => write!(
                    out,
                    "C{} {} {} {} {} {}",
                    num(a[0]),
                    num(a[1]),
                    num(b[0]),
                    num(b[1]),
                    num(p[0]),
                    num(p[1])
                ),
                Cmd::Arc { radii, rotation, large, sweep, to } => write!(
                    out,
                    "A{} {} {} {} {} {} {}",
                    num(radii[0]),
                    num(radii[1]),
                    num(rotation),
                    u8::from(large),
                    u8::from(sweep),
                    num(to[0]),
                    num(to[1])
                ),
                Cmd::Close => write!(out, "Z"),
            };
        }
        out
    }

    /// The same shape with every arc replaced by cubics, for painters without arcs.
    pub fn without_arcs(&self) -> Path {
        let mut cmds = Vec::with_capacity(self.cmds.len());
        let (mut pen, mut start) = ([0.; 2], [0.; 2]);
        for &cmd in &self.cmds {
            match cmd {
                Cmd::Arc { radii, rotation, large, sweep, to } => {
                    arc_cubics(pen, radii, rotation, large, sweep, to, &mut cmds);
                    pen = to;
                }
                other => {
                    cmds.push(other);
                    match other {
                        Cmd::Move(p) => (pen, start) = (p, p),
                        Cmd::Line(p) | Cmd::Quad(_, p) | Cmd::Cubic(_, _, p) => pen = p,
                        _ => pen = start,
                    }
                }
            }
        }
        Path { cmds }
    }

    /// Straight-line versions of each subpath, `steps` segments to a curve.
    pub fn flatten(&self, steps: usize) -> Vec<Vec<Pt>> {
        let steps = steps.max(1);
        let mut runs: Vec<Vec<Pt>> = Vec::new();
        let mut run: Vec<Pt> = Vec::new();
        for cmd in self.without_arcs().cmds {
            let pen = run.last().copied().unwrap_or_default();
            match cmd {
                Cmd::Move(p) => {
                    if run.len() > 1 {
                        runs.push(std::mem::take(&mut run));
                    }
                    run = vec![p];
                }
                Cmd::Line(p) => run.push(p),
                Cmd::Quad(c, p) => {
                    for i in 1..=steps {
                        let t = i as f32 / steps as f32;
                        run.push(lerp(lerp(pen, c, t), lerp(c, p, t), t));
                    }
                }
                Cmd::Cubic(a, b, p) => {
                    for i in 1..=steps {
                        run.push(cubic(pen, a, b, p, i as f32 / steps as f32));
                    }
                }
                Cmd::Close => {
                    if let Some(first) = run.first().copied() {
                        if pen != first {
                            run.push(first);
                        }
                        runs.push(std::mem::replace(&mut run, vec![first]));
                    }
                }
                Cmd::Arc { .. } => {}
            }
        }
        if run.len() > 1 {
            runs.push(run);
        }
        runs
    }

    /// Smallest box holding the path, as low and high corners.
    pub fn bounds(&self) -> Option<(Pt, Pt)> {
        bounds(self.flatten(16).iter().flatten().copied())
    }
}

/// Smallest box holding the points.
pub(crate) fn bounds(points: impl IntoIterator<Item = Pt>) -> Option<(Pt, Pt)> {
    points.into_iter().fold(None, |acc, p| {
        let (lo, hi) = acc.unwrap_or((p, p));
        Some(([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]))
    })
}

pub(crate) fn lerp(a: Pt, b: Pt, t: f32) -> Pt {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn cubic(p: Pt, a: Pt, b: Pt, q: Pt, t: f32) -> Pt {
    let (l, m, n) = (lerp(p, a, t), lerp(a, b, t), lerp(b, q, t));
    lerp(lerp(l, m, t), lerp(m, n, t), t)
}

/// Three decimals, without trailing zeros.
pub(crate) fn num(v: f32) -> String {
    let text = format!("{v:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

fn arc_cubics(from: Pt, radii: Pt, rotation: f32, large: bool, sweep: bool, to: Pt, out: &mut Vec<Cmd>) {
    let (mut rx, mut ry) = (radii[0].abs(), radii[1].abs());
    if rx < 1e-6 || ry < 1e-6 || from == to {
        out.push(Cmd::Line(to));
        return;
    }
    // Endpoint to centre form, as set out in the SVG specification.
    let (sin, cos) = rotation.to_radians().sin_cos();
    let (hx, hy) = ((from[0] - to[0]) / 2., (from[1] - to[1]) / 2.);
    let (x, y) = (cos * hx + sin * hy, cos * hy - sin * hx);
    let grow = (x / rx).powi(2) + (y / ry).powi(2);
    if grow > 1. {
        rx *= grow.sqrt();
        ry *= grow.sqrt();
    }
    let den = (rx * y).powi(2) + (ry * x).powi(2);
    let mut k = (((rx * ry).powi(2) - den).max(0.) / den).sqrt();
    if large == sweep {
        k = -k;
    }
    let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
    let mid = lerp(from, to, 0.5);
    let center = [cos * cx - sin * cy + mid[0], sin * cx + cos * cy + mid[1]];
    let start = ((y - cy) / ry).atan2((x - cx) / rx);
    let end = ((-y - cy) / ry).atan2((-x - cx) / rx);
    let mut turn = end - start;
    if sweep && turn < 0. {
        turn += std::f32::consts::TAU;
    } else if !sweep && turn > 0. {
        turn -= std::f32::consts::TAU;
    }
    let parts = (turn.abs() / std::f32::consts::FRAC_PI_2 - 1e-3).ceil().max(1.) as usize;
    let step = turn / parts as f32;
    let handle = 4. / 3. * (step / 4.).tan();
    let place =
        |u: f32, v: f32| [center[0] + cos * rx * u - sin * ry * v, center[1] + sin * rx * u + cos * ry * v];
    for i in 0..parts {
        let (s0, c0) = (start + step * i as f32).sin_cos();
        let (s1, c1) = (start + step * (i + 1) as f32).sin_cos();
        out.push(Cmd::Cubic(
            place(c0 - handle * s0, s0 + handle * c0),
            place(c1 + handle * s1, s1 - handle * c1),
            if i + 1 == parts { to } else { place(c1, s1) },
        ));
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn path(mut self) -> Option<Path> {
        let mut cmds = Vec::new();
        let (mut pen, mut start) = ([0.0_f32; 2], [0.0_f32; 2]);
        let mut smooth = None;
        let mut op = 0u8;
        loop {
            self.skip();
            let Some(&next) = self.bytes.get(self.at) else { break };
            if next.is_ascii_alphabetic() {
                op = next;
                self.at += 1;
            } else if op == 0 || op.eq_ignore_ascii_case(&b'z') {
                return None;
            }
            let base = if op.is_ascii_lowercase() { pen } else { [0.; 2] };
            let mut handle = None;
            match op.to_ascii_lowercase() {
                b'm' => {
                    pen = self.point(base)?;
                    start = pen;
                    cmds.push(Cmd::Move(pen));
                    // Further pairs after a move are lines.
                    op = if op == b'm' { b'l' } else { b'L' };
                }
                b'l' => {
                    pen = self.point(base)?;
                    cmds.push(Cmd::Line(pen));
                }
                b'h' => {
                    pen[0] = base[0] + self.number()?;
                    cmds.push(Cmd::Line(pen));
                }
                b'v' => {
                    pen[1] = base[1] + self.number()?;
                    cmds.push(Cmd::Line(pen));
                }
                b'q' => {
                    let c = self.point(base)?;
                    pen = self.point(base)?;
                    cmds.push(Cmd::Quad(c, pen));
                }
                kind @ (b'c' | b's') => {
                    let a = if kind == b'c' { self.point(base)? } else { smooth.unwrap_or(pen) };
                    let b = self.point(base)?;
                    pen = self.point(base)?;
                    handle = Some([2. * pen[0] - b[0], 2. * pen[1] - b[1]]);
                    cmds.push(Cmd::Cubic(a, b, pen));
                }
                b'a' => {
                    let radii = [self.number()?, self.number()?];
                    let rotation = self.number()?;
                    let (large, sweep) = (self.flag()?, self.flag()?);
                    pen = self.point(base)?;
                    cmds.push(Cmd::Arc { radii, rotation, large, sweep, to: pen });
                }
                b'z' => {
                    pen = start;
                    cmds.push(Cmd::Close);
                }
                _ => return None,
            }
            smooth = handle;
        }
        matches!(cmds.first(), None | Some(Cmd::Move(_))).then_some(Path { cmds })
    }

    fn skip(&mut self) {
        while self.bytes.get(self.at).is_some_and(|b| b.is_ascii_whitespace() || *b == b',') {
            self.at += 1;
        }
    }

    fn point(&mut self, base: Pt) -> Option<Pt> {
        Some([base[0] + self.number()?, base[1] + self.number()?])
    }

    /// Arc flags may be written with nothing between them and the next number.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let flag = match self.bytes.get(self.at)? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.at += 1;
        Some(flag)
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let from = self.at;
        if matches!(self.bytes.get(self.at), Some(b'-' | b'+')) {
            self.at += 1;
        }
        let mut dot = false;
        while let Some(b) = self.bytes.get(self.at) {
            match b {
                b'0'..=b'9' => {}
                b'.' if !dot => dot = true,
                _ => break,
            }
            self.at += 1;
        }
        let value: f32 = std::str::from_utf8(self.bytes.get(from..self.at)?).ok()?.parse().ok()?;
        value.is_finite().then_some(value)
    }
}
