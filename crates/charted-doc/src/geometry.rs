//! Minimal 2-D geometry for text-line polygons.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Polygon(pub Vec<Point>);

impl Polygon {
    pub fn from_rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Polygon(vec![
            Point::new(x0, y0),
            Point::new(x1, y0),
            Point::new(x1, y1),
            Point::new(x0, y1),
        ])
    }

    /// Axis-aligned bounding box as (min_x, min_y, max_x, max_y).
    pub fn bbox(&self) -> Option<(f32, f32, f32, f32)> {
        let first = self.0.first()?;
        let mut b = (first.x, first.y, first.x, first.y);
        for p in &self.0 {
            b.0 = b.0.min(p.x);
            b.1 = b.1.min(p.y);
            b.2 = b.2.max(p.x);
            b.3 = b.3.max(p.y);
        }
        Some(b)
    }

    /// Signed area (positive when counter-clockwise in a y-up system).
    pub fn signed_area(&self) -> f32 {
        let n = self.0.len();
        if n < 3 {
            return 0.0;
        }
        let mut s = 0.0;
        for i in 0..n {
            let a = self.0[i];
            let b = self.0[(i + 1) % n];
            s += a.x * b.y - b.x * a.y;
        }
        s / 2.0
    }

    pub fn area(&self) -> f32 {
        self.signed_area().abs()
    }

    pub fn is_convex(&self) -> bool {
        let n = self.0.len();
        if n < 3 {
            return false;
        }
        let mut sign = 0i8;
        for i in 0..n {
            let a = self.0[i];
            let b = self.0[(i + 1) % n];
            let c = self.0[(i + 2) % n];
            let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
            let s = if cross > 1e-6 {
                1
            } else if cross < -1e-6 {
                -1
            } else {
                0
            };
            if s != 0 {
                if sign == 0 {
                    sign = s;
                } else if sign != s {
                    return false;
                }
            }
        }
        true
    }

    fn oriented_ccw(&self) -> Vec<Point> {
        let mut v = self.0.clone();
        if self.signed_area() < 0.0 {
            v.reverse();
        }
        v
    }

    /// Intersection-over-union. Exact for convex polygons (Sutherland-Hodgman
    /// clipping). If either polygon is degenerate or concave, the bounding
    /// boxes are compared instead; text-line quads are convex in practice.
    pub fn iou(&self, other: &Polygon) -> f32 {
        if self.0.len() < 3 || other.0.len() < 3 {
            return 0.0;
        }
        if self.is_convex() && other.is_convex() {
            let inter = clip_area(&self.oriented_ccw(), &other.oriented_ccw());
            let union = self.area() + other.area() - inter;
            return if union <= 0.0 {
                0.0
            } else {
                (inter / union).clamp(0.0, 1.0)
            };
        }
        match (self.bbox(), other.bbox()) {
            (Some(a), Some(b)) => {
                let w = (a.2.min(b.2) - a.0.max(b.0)).max(0.0);
                let h = (a.3.min(b.3) - a.1.max(b.1)).max(0.0);
                let inter = w * h;
                let area = |r: (f32, f32, f32, f32)| (r.2 - r.0) * (r.3 - r.1);
                let union = area(a) + area(b) - inter;
                if union <= 0.0 {
                    0.0
                } else {
                    (inter / union).clamp(0.0, 1.0)
                }
            }
            _ => 0.0,
        }
    }
}

fn clip_area(subject: &[Point], clip: &[Point]) -> f32 {
    let mut output: Vec<Point> = subject.to_vec();
    let n = clip.len();
    for i in 0..n {
        if output.is_empty() {
            return 0.0;
        }
        let a = clip[i];
        let b = clip[(i + 1) % n];
        let inside = |p: Point| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x) >= 0.0;
        let input = std::mem::take(&mut output);
        for j in 0..input.len() {
            let cur = input[j];
            let prev = input[(j + input.len() - 1) % input.len()];
            match (inside(cur), inside(prev)) {
                (true, true) => output.push(cur),
                (true, false) => {
                    output.push(intersect(prev, cur, a, b));
                    output.push(cur);
                }
                (false, true) => output.push(intersect(prev, cur, a, b)),
                (false, false) => {}
            }
        }
    }
    Polygon(output).area()
}

fn intersect(p1: Point, p2: Point, a: Point, b: Point) -> Point {
    let (x1, y1, x2, y2) = (p1.x, p1.y, p2.x, p2.y);
    let (x3, y3, x4, y4) = (a.x, a.y, b.x, b.y);
    let den = (x1 - x2) * (y3 - y4) - (y1 - y2) * (x3 - x4);
    if den.abs() < 1e-9 {
        return p2;
    }
    let t = ((x1 - x3) * (y3 - y4) - (y1 - y3) * (x3 - x4)) / den;
    Point::new(x1 + t * (x2 - x1), y1 + t * (y2 - y1))
}
