//! Minimal 2D geometry, so that this crate stays free of dependencies.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }

    pub fn distance_sq(self, other: Self) -> f32 {
        let (dx, dy) = (self.x - other.x, self.y - other.y);
        dx * dx + dy * dy
    }

    pub fn distance(self, other: Self) -> f32 {
        self.distance_sq(other).sqrt()
    }

    pub fn lerp(self, other: Self, t: f32) -> Self {
        Self::new(self.x + (other.x - self.x) * t, self.y + (other.y - self.y) * t)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub min: Point,
    pub max: Point,
}

impl Rect {
    pub fn center(&self) -> Point {
        self.min.lerp(self.max, 0.5)
    }

    pub fn width(&self) -> f32 {
        self.max.x - self.min.x
    }

    pub fn height(&self) -> f32 {
        self.max.y - self.min.y
    }

    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.min.x && p.x < self.max.x && p.y >= self.min.y && p.y < self.max.y
    }

    /// Squared distance to the closest point of the rectangle, 0 inside.
    pub fn distance_sq(&self, p: Point) -> f32 {
        let dx = (self.min.x - p.x).max(p.x - self.max.x).max(0.0);
        let dy = (self.min.y - p.y).max(p.y - self.max.y).max(0.0);
        dx * dx + dy * dy
    }
}

pub fn path_length(path: &[Point]) -> f32 {
    path.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// Writes `out.len()` points spread evenly along `path`.
///
/// Resampling by distance rather than by time makes the decoder indifferent to
/// how fast the finger moved. `path` must not be empty.
pub fn resample(path: &[Point], out: &mut [Point]) {
    let last = path[path.len() - 1];
    let step = path_length(path) / (out.len() - 1).max(1) as f32;
    out.fill(last);
    out[0] = path[0];
    if step <= 0.0 {
        return;
    }
    let (mut next, mut walked) = (1, 0.0);
    for w in path.windows(2) {
        let segment = w[0].distance(w[1]);
        while next < out.len() - 1 && walked + segment >= step * next as f32 {
            out[next] = w[0].lerp(w[1], (step * next as f32 - walked) / segment);
            next += 1;
        }
        walked += segment;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resampling_is_even_and_keeps_both_ends() {
        let path = [Point::new(0.0, 0.0), Point::new(3.0, 0.0), Point::new(3.0, 1.0)];
        let mut out = [Point::default(); 5];
        resample(&path, &mut out);
        assert_eq!(out[0], path[0]);
        assert_eq!(out[4], path[2]);
        assert!(out.windows(2).all(|w| (w[0].distance(w[1]) - 1.0).abs() < 1e-5));
    }

    #[test]
    fn resampling_a_motionless_finger_does_not_divide_by_zero() {
        let mut out = [Point::default(); 4];
        resample(&[Point::new(2.0, 2.0); 3], &mut out);
        assert!(out.iter().all(|p| *p == Point::new(2.0, 2.0)));
    }
}
