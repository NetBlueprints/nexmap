//! Puts shapes of one colour together, so that a picture of thousands of them is drawn in a
//! few strokes. Nothing changes places with what it covers.

use std::collections::HashMap;

use crate::page::{Edge, Part, Shape, Tone};

/// How a group is painted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    pub tone: Tone,
    pub shade: f32,
    pub opacity: f32,
    pub part: Part,
    pub owner: u16,
    /// Its outline instead of its inside.
    pub edge: Edge,
}

/// Shapes of one paint that nothing comes between.
#[derive(Clone, Debug)]
pub struct Batch {
    pub paint: Paint,
    /// Places in the list of shapes.
    pub shapes: Vec<u32>,
}

/// The side of the squares the page is divided into, to find what lies under a shape.
const CELL: f32 = 24.;
/// More than half an outline, at the smallest it is seen.
const ROOM: f32 = 0.7;

/// What has been placed in a square: its box, its step, and its paint.
type Placed = ([f32; 4], usize, [u32; 5]);

/// Sorts shapes, listed from back to front, into groups to paint one after the other.
pub fn batches(shapes: &[Shape]) -> Vec<Batch> {
    let mut out: Vec<Batch> = Vec::new();
    let mut found: HashMap<(usize, [u32; 5]), usize> = HashMap::new();
    let mut steps: Vec<usize> = Vec::new();
    let mut grid: HashMap<(i32, i32), Vec<Placed>> = HashMap::new();
    let mut place = |index: usize, bounds: [f32; 4], paint: Paint, out: &mut Vec<Batch>| {
        let key = key(&paint);
        let cells = |b: [f32; 4]| {
            let c = |v: f32| (v / CELL).floor().clamp(-4000., 4000.) as i32;
            let (x0, y0, x1, y1) = (c(b[0]), c(b[1]), c(b[2]), c(b[3]));
            (x0..=x1).flat_map(move |x| (y0..=y1).map(move |y| (x, y)))
        };
        let mut step = 0;
        for cell in cells(bounds) {
            for (other, at, paint) in grid.get(&cell).into_iter().flatten() {
                let meet = other[0] < bounds[2]
                    && bounds[0] < other[2]
                    && other[1] < bounds[3]
                    && bounds[1] < other[3];
                if meet {
                    step = step.max(if *paint == key { *at } else { at + 1 });
                }
            }
        }
        for cell in cells(bounds) {
            grid.entry(cell).or_default().push((bounds, step, key));
        }
        let batch = *found.entry((step, key)).or_insert_with(|| {
            out.push(Batch { paint, shapes: Vec::new() });
            steps.push(step);
            out.len() - 1
        });
        if let Some(batch) = out.get_mut(batch) {
            batch.shapes.push(index as u32);
        }
    };
    for (i, shape) in shapes.iter().enumerate() {
        let b = shape.bounds();
        let paint = Paint {
            tone: shape.tone,
            shade: shape.shade,
            opacity: shape.opacity,
            part: shape.part,
            owner: shape.owner,
            edge: Edge::None,
        };
        if shape.fill {
            place(i, b, paint, &mut out);
        }
        if shape.edge != Edge::None {
            let b = [b[0] - ROOM, b[1] - ROOM, b[2] + ROOM, b[3] + ROOM];
            // The colour of a line is that of its strength, whatever it goes round.
            let paint = Paint { tone: Tone::Ink, shade: 0., part: Part::Still, edge: shape.edge, ..paint };
            place(i, b, paint, &mut out);
        }
    }
    let mut order: Vec<(usize, Batch)> = steps.into_iter().zip(out).collect();
    order.sort_by_key(|(step, _)| *step);
    order.into_iter().map(|(_, batch)| batch).collect()
}

fn key(p: &Paint) -> [u32; 5] {
    let (kind, tone) = p.tone.code();
    let part = match p.part {
        Part::Still => 0,
        Part::Picture => 1,
        // Lights that go together are one group, and the rest keep their own time.
        Part::Lamp(kind, place) => 2 + kind as u32 * 16 + u32::from(place % 7),
    };
    [
        kind,
        tone,
        (p.shade * 64.).round() as i32 as u32,
        (p.opacity * 64.) as u32,
        part << 24 | (p.edge as u32) << 16 | u32::from(p.owner),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f32, tone: Tone) -> Shape {
        Shape::new(vec![[x, 0.], [x + 10., 0.], [x + 10., 10.], [x, 10.]], tone)
    }

    #[test]
    fn what_lies_apart_is_painted_together_and_what_covers_stays_on_top() {
        // Two apart, one over the first, and one more of the first kind over that.
        let shapes = [
            square(0., Tone::Wall),
            square(50., Tone::Wall),
            square(5., Tone::Floor),
            square(8., Tone::Wall),
        ];
        let groups: Vec<Vec<u32>> = batches(&shapes).into_iter().map(|b| b.shapes).collect();
        assert_eq!(groups, [vec![0, 1], vec![2], vec![3]]);
    }
}
