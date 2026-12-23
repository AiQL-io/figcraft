//! Lines between boxes as smooth curves: one bend from end to end where nothing is in the way, and
//! only as many more as it takes to pass what is.

use figcraft_geom::{BezPath, Point, Rect};

/// Space a line keeps from what it passes.
const CLEAR: f64 = 7.0;

/// A place on the way, as `(along, across)` the flow.
type Knot = (f64, f64);

/// The slopes at `knots` that make a curve through them with no wave of its own: level at both ends
/// and wherever the line turns back, in between those of the ways to and from there.
fn slopes(knots: &[Knot]) -> Vec<f64> {
    let way = |a: Knot, b: Knot| (b.1 - a.1) / (b.0 - a.0);
    let inner = knots.windows(3).map(|w| {
        let (a, b) = (way(w[0], w[1]), way(w[1], w[2]));
        if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) }
    });
    std::iter::once(0.0).chain(inner).chain([0.0]).take(knots.len()).collect()
}

/// Where across the piece from `a` to `b` is, `t` of the way along.
fn across((a, b): (Knot, Knot), (m0, m1): (f64, f64), t: f64) -> f64 {
    let (h, u) = (b.0 - a.0, 1.0 - t);
    a.1 * u * u * (1.0 + 2.0 * t) + m0 * h * t * u * u + b.1 * t * t * (3.0 - 2.0 * t) - m1 * h * t * t * u
}

/// The first place where the curve through `knots` runs into one of `walls`: its piece, and how far
/// along the flow.
fn hit(knots: &[Knot], walls: &[Rect]) -> Option<(usize, f64)> {
    let m = slopes(knots);
    for (i, w) in knots.windows(2).enumerate() {
        let n = ((w[1].0 - w[0].0).abs() / 6.0).ceil().clamp(4.0, 200.0) as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let at = Point::new(w[0].0 + (w[1].0 - w[0].0) * t, across((w[0], w[1]), (m[i], m[i + 1]), t));
            if walls.iter().any(|r| r.contains(at)) {
                return Some((i, at.x));
            }
        }
    }
    None
}

/// How hard the curve through `knots` bends.
fn strain(knots: &[Knot]) -> f64 {
    let m = slopes(knots);
    knots
        .windows(2)
        .enumerate()
        .map(|(i, w)| {
            let h = (w[1].0 - w[0].0).abs().max(1.0);
            let way = (w[1].1 - w[0].1) / (w[1].0 - w[0].0);
            // The curve's bend, squared, over the piece.
            let (a, b) = (m[i] - way, m[i + 1] - way);
            4.0 * (a * a + a * b + b * b) / h
        })
        .sum()
}

/// The line through as few of `points` as keep it off `walls`, always through `by` (its label).
/// `upright`: the flow runs down or up the page.
pub(super) fn smooth(points: &[Point], by: Option<Point>, walls: &[Rect], upright: bool) -> BezPath {
    let turn = |p: Point| if upright { (p.y, p.x) } else { (p.x, p.y) };
    let back = |k: Knot| if upright { Point::new(k.1, k.0) } else { Point::new(k.0, k.1) };
    let mut path = BezPath::new();
    let (Some(first), Some(last)) = (points.first().map(|p| turn(*p)), points.last().map(|p| turn(*p))) else { return path };
    let sign = (last.0 - first.0).signum();
    let between = |a: f64, x: f64, b: f64| (x - a) * sign > 0.5 && (b - x) * sign > 0.5;
    let walls: Vec<Rect> =
        walls.iter().map(|r| if upright { Rect::new(r.y0, r.x0, r.y1, r.x1) } else { *r }).map(|r| r.inflate(0.0, CLEAR)).collect();
    // Where the way runs straight, anywhere along it will do.
    let mut way: Vec<Knot> = Vec::with_capacity(points.len() * 3);
    for w in points.windows(2) {
        let (a, b) = (turn(w[0]), turn(w[1]));
        way.push(a);
        if (a.1 - b.1).abs() < 0.01 {
            way.extend([0.25, 0.5, 0.75].map(|t| (a.0 + (b.0 - a.0) * t, a.1)));
        }
    }
    let mut knots = vec![first];
    knots.extend(by.map(turn).filter(|k| between(first.0, k.0, last.0)));
    knots.push(last);
    for _ in 0..points.len() {
        let Some((piece, at)) = hit(&knots, &walls) else { break };
        let (a, b) = (knots[piece], knots[piece + 1]);
        let near: Vec<Knot> = way.iter().copied().filter(|k| between(a.0, k.0, b.0)).collect();
        // Level with where the way goes, but anywhere along it.
        let anywhere = near.iter().flat_map(|k| (1..12).map(|i| (a.0 + (b.0 - a.0) * f64::from(i) / 12.0, k.1)));
        let tried = near.iter().copied().chain(anywhere).filter(|k| between(a.0, k.0, b.0));
        // The gentlest place that clears everything, else the one nearest to what is hit.
        let with = |k: Knot| {
            let mut all = knots.clone();
            all.insert(piece + 1, k);
            all
        };
        let clear = tried.map(with).filter(|all| hit(all, &walls).is_none()).min_by(|a, b| strain(a).total_cmp(&strain(b)));
        if let Some(all) = clear {
            knots = all;
            break;
        }
        let Some(k) = near.into_iter().min_by(|p, q| (p.0 - at).abs().total_cmp(&(q.0 - at).abs())) else { break };
        knots.insert(piece + 1, k);
    }
    let m = slopes(&knots);
    path.move_to(back(first));
    for (i, w) in knots.windows(2).enumerate() {
        let third = (w[1].0 - w[0].0) / 3.0;
        let (c, d) = ((w[0].0 + third, w[0].1 + m[i] * third), (w[1].0 - third, w[1].1 - m[i + 1] * third));
        path.curve_to(back(c), back(d), back(w[1]));
    }
    path
}

#[cfg(test)]
mod tests {
    use figcraft_geom::kurbo::{ParamCurve as _, PathSeg};

    use super::*;

    const WAY: [Point; 6] = [
        Point::new(0.0, 0.0),
        Point::new(0.0, 30.0),
        Point::new(90.0, 60.0),
        Point::new(90.0, 120.0),
        Point::new(20.0, 150.0),
        Point::new(20.0, 200.0),
    ];

    #[test]
    fn a_line_with_nothing_in_its_way_is_one_bend() {
        assert_eq!(smooth(&WAY, None, &[], true).segments().count(), 1);
    }

    #[test]
    fn a_line_goes_round_a_box_without_a_corner() {
        let wall = Rect::new(-40.0, 62.0, 60.0, 118.0);
        let segs: Vec<PathSeg> = smooth(&WAY, None, &[wall], true).segments().collect();
        assert!(segs.iter().all(|s| (0..=50).all(|t| !wall.contains(s.eval(f64::from(t) / 50.0)))), "{segs:?}");
        for w in segs.windows(2) {
            let (a, b) = (w[0].to_cubic(), w[1].to_cubic());
            let (into, out) = (a.p3 - a.p2, b.p1 - b.p0);
            assert!(into.cross(out).abs() < 0.01 * into.hypot() * out.hypot() + 1e-6 && into.dot(out) > 0.0, "a corner: {into:?} {out:?}");
        }
    }
}
