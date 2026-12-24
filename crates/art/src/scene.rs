//! Empty-state illustrations: two inks, muted, with one bright part.

use crate::path::{Path, Pt};
use crate::theme::{Theme, hex};
use std::fmt::Write;

/// Width and height every scene is drawn in.
pub const SCENE_SIZE: Pt = [240., 160.];

/// What a shape does in a scene. The names and weights follow the design kit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    /// Dashed background line.
    Faint,
    /// Accent wash behind a drawing.
    Tint,
    /// The drawing.
    Line,
    /// A lighter inner line.
    Dim,
    /// Small resting dots in ink.
    Orbit,
    /// The bright line.
    Spark,
    /// The bright dot.
    Node,
    /// Paper-coloured line on top of a node.
    Mark,
    /// Paper-coloured fill, to hide what is behind.
    Paper,
}

/// How to paint a role: a stroke, a fill, or neither for the part not used.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Stroke width, or zero for a filled shape.
    pub stroke: f32,
    pub dash: Option<[f32; 2]>,
    pub opacity: f32,
    /// True when it takes the accent instead of the muted ink.
    pub accent: bool,
}

impl Role {
    /// The kit's weights for this role.
    pub fn style(self) -> Style {
        let (stroke, dash, opacity, accent) = match self {
            Role::Faint => (1.25, Some([3., 4.]), 0.4, false),
            Role::Tint => (0., None, 0.12, true),
            Role::Line => (2., None, 1., false),
            Role::Dim => (1.5, None, 0.5, false),
            Role::Orbit => (0., None, 0.55, false),
            Role::Spark => (2., None, 1., true),
            Role::Node => (0., None, 1., true),
            Role::Mark => (2.5, None, 1., false),
            Role::Paper => (0., None, 1., false),
        };
        Style { stroke, dash, opacity, accent }
    }
}

/// One shape in a scene.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneShape {
    pub role: Role,
    pub path: Path,
}

/// An illustration for a screen with nothing on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scene {
    /// A new design with no devices.
    EmptyCanvas,
    /// A rack with nothing mounted.
    EmptyRack,
    /// Devices but no links.
    NoLinks,
    /// A search that found nothing.
    NoMatches,
    /// Every check passed.
    AllClear,
    /// A path check that could not get through.
    PathBlocked,
    /// No earlier versions.
    NoHistory,
    /// Waiting for a file to import.
    DropFile,
    /// No designs saved yet.
    NoProjects,
}

impl Scene {
    /// Every scene.
    pub const ALL: [Scene; 9] = [
        Scene::EmptyCanvas,
        Scene::EmptyRack,
        Scene::NoLinks,
        Scene::NoMatches,
        Scene::AllClear,
        Scene::PathBlocked,
        Scene::NoHistory,
        Scene::DropFile,
        Scene::NoProjects,
    ];

    /// A stable word for the scene.
    pub fn slug(self) -> &'static str {
        match self {
            Scene::EmptyCanvas => "empty-canvas",
            Scene::EmptyRack => "empty-rack",
            Scene::NoLinks => "no-links",
            Scene::NoMatches => "no-matches",
            Scene::AllClear => "all-clear",
            Scene::PathBlocked => "path-blocked",
            Scene::NoHistory => "no-history",
            Scene::DropFile => "drop-file",
            Scene::NoProjects => "no-projects",
        }
    }

    /// The scene's shapes in painting order.
    pub fn shapes(self) -> Vec<SceneShape> {
        let mut c = Canvas(Vec::new());
        match self {
            Scene::EmptyCanvas => empty_canvas(&mut c),
            Scene::EmptyRack => empty_rack(&mut c),
            Scene::NoLinks => no_links(&mut c),
            Scene::NoMatches => no_matches(&mut c),
            Scene::AllClear => all_clear(&mut c),
            Scene::PathBlocked => path_blocked(&mut c),
            Scene::NoHistory => no_history(&mut c),
            Scene::DropFile => drop_file(&mut c),
            Scene::NoProjects => no_projects(&mut c),
        }
        c.0
    }
}

/// A scene as a complete SVG.
pub fn scene_svg(scene: Scene, theme: Theme) -> String {
    let [w, h] = SCENE_SIZE;
    let mut out = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" fill="none" stroke-linecap="round" stroke-linejoin="round">"#
    );
    for shape in scene.shapes() {
        let style = shape.role.style();
        let paper = matches!(shape.role, Role::Mark | Role::Paper);
        let colour = if paper {
            theme.page()
        } else if style.accent {
            theme.accent()
        } else {
            [150, 150, 150]
        };
        let (paint, width) = if style.stroke > 0. { ("stroke", style.stroke) } else { ("fill", 0.) };
        // Writing to a string cannot fail.
        let _ = write!(
            out,
            r#"<path {paint}="{}" opacity="{}" d="{}""#,
            hex(colour),
            style.opacity,
            shape.path.to_svg()
        );
        if width > 0. {
            let _ = write!(out, r#" stroke-width="{width}""#);
        }
        if let Some([on, off]) = style.dash {
            let _ = write!(out, r#" stroke-dasharray="{on} {off}""#);
        }
        out.push_str("/>");
    }
    out.push_str("</svg>");
    out
}

struct Canvas(Vec<SceneShape>);

impl Canvas {
    fn add(&mut self, role: Role, d: &str) {
        self.0.push(SceneShape { role, path: Path::art(d) });
    }

    fn rect(&mut self, role: Role, [x, y]: Pt, [w, h]: Pt, r: f32) {
        self.add(
            role,
            &format!(
                "M{} {y}h{}a{r} {r} 0 0 1 {r} {r}v{}a{r} {r} 0 0 1 -{r} {r}h-{}a{r} {r} 0 0 1 -{r} -{r}v-{}a{r} {r} 0 0 1 {r} -{r}z",
                x + r,
                w - 2. * r,
                h - 2. * r,
                w - 2. * r,
                h - 2. * r
            ),
        );
    }

    /// A tinted, outlined box that hides what is behind it.
    fn case(&mut self, at: Pt, size: Pt, r: f32) {
        self.rect(Role::Paper, at, size, r);
        self.rect(Role::Tint, at, size, r);
        self.rect(Role::Line, at, size, r);
    }

    fn dot(&mut self, role: Role, c: Pt, r: f32) {
        self.0.push(SceneShape { role, path: Path::circle(c, r) });
    }

    fn grid(&mut self, [x0, y0]: Pt, [x1, y1]: Pt, step: f32) {
        let mut x = x0;
        while x <= x1 + 0.1 {
            self.add(Role::Faint, &format!("M{x} {y0}V{y1}"));
            x += step;
        }
        let mut y = y0;
        while y <= y1 + 0.1 {
            self.add(Role::Faint, &format!("M{x0} {y}H{x1}"));
            y += step;
        }
    }
}

fn empty_canvas(c: &mut Canvas) {
    c.grid([20., 20.], [220., 140.], 20.);
    // One device put down, two places waiting.
    c.add(Role::Spark, "M98 90h14a8 8 0 0 0 8 -8V58a8 8 0 0 1 8 -8h10");
    c.rect(Role::Paper, [140., 32.], [54., 36.], 6.);
    c.rect(Role::Dim, [140., 32.], [54., 36.], 6.);
    c.add(Role::Dim, "M167 44v12M161 50h12");
    c.rect(Role::Paper, [140., 98.], [54., 30.], 6.);
    c.rect(Role::Faint, [140., 98.], [54., 30.], 6.);
    c.case([40., 72.], [58., 36.], 6.);
    c.dot(Role::Node, [52., 90.], 3.);
    c.add(Role::Dim, "M64 84h22M64 96h14");
    c.dot(Role::Node, [98., 90.], 3.);
    c.add(Role::Paper, "M126 74l20 8-8.500 3.500-3.500 8.500z");
    c.add(Role::Line, "M126 74l20 8-8.500 3.500-3.500 8.500z");
}

fn empty_rack(c: &mut Canvas) {
    c.add(Role::Faint, "M30 144H210");
    c.rect(Role::Tint, [58., 14.], [76., 126.], 6.);
    for i in 0..6 {
        let y = 24. + i as f32 * 18.;
        if i != 3 {
            c.rect(Role::Faint, [70., y], [52., 12.], 2.);
        }
        c.dot(Role::Orbit, [64., y + 6.], 1.4);
        c.dot(Role::Orbit, [128., y + 6.], 1.4);
    }
    c.rect(Role::Line, [58., 14.], [76., 126.], 6.);
    c.add(Role::Line, "M68 140v4M124 140v4");
    // The first unit, on its way in.
    c.rect(Role::Paper, [104., 76.], [78., 16.], 3.);
    c.rect(Role::Line, [104., 76.], [78., 16.], 3.);
    c.dot(Role::Node, [113., 84.], 2.6);
    c.add(Role::Dim, "M122 84h26M156 81v6M162 81v6M168 81v6M174 81v6");
    c.add(Role::Spark, "M206 84h-14M198 78l-6 6 6 6");
}

fn no_links(c: &mut Canvas) {
    c.add(Role::Faint, "M24 138H216");
    // A new cable, still coiled.
    c.dot(Role::Tint, [120., 72.], 44.);
    for r in [44., 37., 30.] {
        c.0.push(SceneShape { role: Role::Line, path: Path::circle([120., 72.], r) });
    }
    c.add(Role::Line, "M120 116C96 116 92 126 74 126H58");
    c.add(Role::Line, "M120 116C144 116 148 126 166 126H182");
    for x in [42., 182.] {
        c.rect(Role::Paper, [x, 119.], [16., 14.], 2.5);
        c.rect(Role::Line, [x, 119.], [16., 14.], 2.5);
    }
    c.add(Role::Spark, "M34 123h7M34 129h7M199 123h7M199 129h7");
    // Two ties hold it.
    c.rect(Role::Paper, [114., 23.], [12., 24.], 2.);
    c.rect(Role::Line, [114., 23.], [12., 24.], 2.);
    c.dot(Role::Node, [120., 72.], 5.);
    c.add(Role::Dim, "M106 72h6M128 72h6");
}

fn no_matches(c: &mut Canvas) {
    // The network carries on around the lens; under it there is nothing.
    c.add(Role::Dim, "M34 44H74L98 68M206 40H166L142 60M40 122H70L96 98M208 120H176");
    c.add(Role::Faint, "M34 44V122M206 40V120M40 122H208");
    for p in [[34., 44.], [206., 40.], [40., 122.], [208., 120.], [74., 44.], [166., 40.]] {
        c.dot(Role::Paper, p, 5.);
        c.dot(Role::Orbit, p, 4.);
    }
    let lens = [118., 76.];
    c.dot(Role::Paper, lens, 36.);
    c.dot(Role::Tint, lens, 36.);
    c.dot(Role::Line, lens, 36.);
    c.dot(Role::Faint, lens, 14.);
    c.dot(Role::Node, lens, 3.);
    c.add(Role::Line, "M144 102l9 9");
    c.add(Role::Paper, "M151 113l5-5 21 21a3.500 3.500 0 0 1-5 5z");
    c.add(Role::Line, "M151 113l5-5 21 21a3.500 3.500 0 0 1-5 5z");
}

fn all_clear(c: &mut Canvas) {
    let o = [120., 80.];
    let hub = |i: usize, r: f32| {
        let a = (i as f32 * 60. - 90.).to_radians();
        [o[0] + r * a.cos(), o[1] + r * a.sin()]
    };
    c.dot(Role::Faint, o, 40.);
    for i in 0..6 {
        let ([ax, ay], [bx, by]) = (hub(i, 60.), hub(i + 1, 60.));
        c.add(Role::Dim, &format!("M{} {}L{ax} {ay}L{bx} {by}", o[0], o[1]));
    }
    for i in 0..6 {
        let p = hub(i, 60.);
        c.dot(Role::Paper, p, 8.);
        c.dot(Role::Line, p, 7.);
        c.dot(Role::Orbit, p, 2.4);
    }
    c.dot(Role::Paper, o, 26.);
    c.dot(Role::Tint, o, 26.);
    c.dot(Role::Node, o, 17.);
    c.add(Role::Mark, "M112 80.500l5.500 5.500 10.500-11.500");
}

fn path_blocked(c: &mut Canvas) {
    c.add(Role::Faint, "M20 132H220");
    c.add(Role::Spark, "M34 84H60L74 62H104");
    c.dot(Role::Node, [34., 84.], 6.);
    c.add(Role::Spark, "M98 54l-5 -8M94 62M100 70l-5 8");
    // Beyond the wall the route is only a plan.
    c.add(Role::Faint, "M142 62H166L180 84H200");
    c.dot(Role::Dim, [206., 84.], 6.);
    let (x, w) = (108., 32.);
    c.rect(Role::Paper, [x, 20.], [w, 112.], 2.);
    c.rect(Role::Tint, [x, 20.], [w, 112.], 2.);
    c.rect(Role::Line, [x, 20.], [w, 112.], 2.);
    for i in 0..7 {
        let y = 20. + 16. * i as f32;
        if i > 0 {
            c.add(Role::Line, &format!("M{x} {y}h{w}"));
        }
        let joint = if i % 2 == 0 { x + 20. } else { x + 11. };
        c.add(Role::Line, &format!("M{joint} {y}v16"));
    }
}

fn no_history(c: &mut Canvas) {
    // One version now; the branches are still to come.
    c.add(Role::Faint, "M76 80H214M112 80C126 80 126 48 142 48H200M146 80C160 80 160 112 176 112H206");
    for p in [[112., 80.], [146., 80.], [184., 80.], [166., 48.], [196., 48.], [196., 112.]] {
        c.dot(Role::Paper, p, 6.);
        c.dot(Role::Dim, p, 5.);
    }
    c.add(Role::Line, "M24 80H34");
    c.dot(Role::Tint, [56., 80.], 22.);
    c.dot(Role::Line, [56., 80.], 22.);
    c.add(Role::Line, "M56 66V80l9 6");
    c.dot(Role::Node, [56., 80.], 4.);
}

fn drop_file(c: &mut Canvas) {
    c.rect(Role::Faint, [36., 20.], [168., 122.], 8.);
    c.add(Role::Paper, "M92 30h40l18 18v52a5 5 0 0 1-5 5H92a5 5 0 0 1-5-5V35a5 5 0 0 1 5-5z");
    c.add(Role::Tint, "M92 30h40l18 18v52a5 5 0 0 1-5 5H92a5 5 0 0 1-5-5V35a5 5 0 0 1 5-5z");
    // Lines of text on the left turn into a network on the right.
    c.add(Role::Dim, "M97 46h20M97 56h12M97 66h16");
    c.add(Role::Line, "M92 30h40l18 18v52a5 5 0 0 1-5 5H92a5 5 0 0 1-5-5V35a5 5 0 0 1 5-5z");
    c.add(Role::Line, "M132 30v13a5 5 0 0 0 5 5h13");
    c.add(Role::Spark, "M100 90h12l12-18h13M112 90h25");
    for p in [[100., 90.], [137., 72.], [137., 90.]] {
        c.dot(Role::Node, p, 3.4);
    }
    c.add(Role::Paper, "M66 108h24l8 10h44l8-10h24v18a6 6 0 0 1-6 6H72a6 6 0 0 1-6-6z");
    c.add(Role::Line, "M66 108h24l8 10h44l8-10h24v18a6 6 0 0 1-6 6H72a6 6 0 0 1-6-6z");
}

fn no_projects(c: &mut Canvas) {
    c.add(Role::Faint, "M28 142H212");
    // A plan chest with one drawer open and a sheet on top.
    c.add(Role::Paper, "M60 66 84 40H176L190 66z");
    c.add(Role::Tint, "M60 66 84 40H176L190 66z");
    c.add(Role::Line, "M60 66 84 40H176L190 66z");
    c.add(Role::Paper, "M88 60 100 46H160L166 60z");
    c.add(Role::Dim, "M88 60 100 46H160L166 60z");
    c.add(Role::Spark, "M100 56h14l12-6h22");
    c.dot(Role::Node, [100., 56.], 3.);
    c.dot(Role::Node, [148., 50.], 3.);
    c.rect(Role::Line, [60., 66.], [130., 72.], 3.);
    c.add(Role::Line, "M60 84H190M60 120H190M70 138v4M180 138v4");
    c.add(Role::Dim, "M117 75h16M117 129h16");
    c.rect(Role::Paper, [50., 88.], [150., 28.], 3.);
    c.rect(Role::Tint, [50., 88.], [150., 28.], 3.);
    c.rect(Role::Line, [50., 88.], [150., 28.], 3.);
    c.rect(Role::Dim, [66., 95.], [32., 14.], 2.);
    c.add(Role::Line, "M116 102h18");
}
