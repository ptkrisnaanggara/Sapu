//! Packs circles tightly around a centre, for the disk map.

use eframe::egui::{Pos2, Rect, Vec2, vec2};

/// Places one circle per size (largest first, area proportional to size) without overlap, scaled to fill `area`.
pub fn pack(sizes: &[f32], area: Rect) -> Vec<(Pos2, f32)> {
    const GAP: f32 = 0.02;
    let top = sizes.first().copied().unwrap_or(1.0).max(f32::MIN_POSITIVE);
    // Tiny entries keep a visible, clickable size.
    let radii: Vec<f32> = sizes.iter().map(|s| (s / top).sqrt().max(0.13)).collect();
    // Prefer spreading along the longer side.
    let squash = (area.height() / area.width().max(1.0)).clamp(0.5, 1.4);
    let mut placed: Vec<(Vec2, f32)> = vec![];
    for &r in &radii {
        let free = |c: Vec2| placed.iter().all(|(o, s)| (*o - c).length() >= r + s + GAP * 0.9);
        let mut best = (f32::MAX, Vec2::ZERO);
        let mut consider = |c: Vec2| {
            let far = vec2(c.x * squash, c.y).length();
            if far < best.0 && free(c) {
                best = (far, c);
            }
        };
        match placed.len() {
            0 => consider(Vec2::ZERO),
            1 => consider(vec2(placed[0].1 + r + GAP, 0.0)),
            n => {
                // The tightest spot always touches two circles already placed.
                for i in 0..n {
                    for j in i + 1..n {
                        let ((a, ra), (b, rb)) = (placed[i], placed[j]);
                        let (da, db, ab) = (ra + r + GAP, rb + r + GAP, b - a);
                        let d = ab.length();
                        if d > da + db {
                            continue;
                        }
                        let x = (d * d + da * da - db * db) / (2.0 * d);
                        let h = (da * da - x * x).max(0.0).sqrt();
                        let (along, across) = (ab / d, vec2(-ab.y, ab.x) / d);
                        consider(a + along * x + across * h);
                        consider(a + along * x - across * h);
                    }
                }
            }
        }
        placed.push((best.1, r));
    }
    let bounds = placed.iter().fold(Rect::NOTHING, |b, (c, r)| b.union(Rect::from_center_size(c.to_pos2(), Vec2::splat(r * 2.0))));
    if placed.is_empty() {
        return vec![];
    }
    // A lone bubble filling the whole map would look like a mistake.
    let scale = (area.width() / bounds.width()).min(area.height() / bounds.height()).min(area.height() * 0.36);
    placed.into_iter().map(|(c, r)| (area.center() + (c.to_pos2() - bounds.center()) * scale, r * scale)).collect()
}

#[test]
fn bubbles_stay_inside_and_apart() {
    let area = Rect::from_min_size(Pos2::new(10.0, 20.0), vec2(600.0, 400.0));
    for sizes in [&[5.0][..], &[3.0, 3.0], &[50.0, 25.0, 10.0, 8.0, 4.0, 2.0, 1.0, 1.0, 0.5, 0.1, 0.0]] {
        let b = pack(sizes, area);
        assert_eq!(b.len(), sizes.len());
        for (i, (c, r)) in b.iter().enumerate() {
            assert!(area.expand(0.5).contains_rect(Rect::from_center_size(*c, Vec2::splat(r * 2.0))));
            assert!(b[i + 1..].iter().all(|(o, s)| (*o - *c).length() >= r + s - 0.5), "{i} bertumpuk");
        }
    }
    let b = pack(&[4.0, 1.0], area);
    assert!((b[0].1 / b[1].1 - 2.0).abs() < 0.01);
}
