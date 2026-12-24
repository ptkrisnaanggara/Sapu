use eframe::egui::{Rect, pos2, vec2};

/// Squarified treemap. `sizes` must be sorted, largest first; returns one rectangle per size.
pub fn layout(sizes: &[f32], mut area: Rect) -> Vec<Rect> {
    let total: f32 = sizes.iter().sum();
    if total <= 0.0 {
        return vec![Rect::NOTHING; sizes.len()];
    }
    let scale = area.area() / total;
    let (mut out, mut i) = (Vec::with_capacity(sizes.len()), 0);
    while i < sizes.len() {
        let side = area.width().min(area.height()).max(0.001);
        // Grow the row while its worst aspect ratio keeps improving.
        let worst = |row: &[f32]| {
            let s: f32 = row.iter().sum::<f32>() * scale;
            let ratio = |a: f32| (side * side * a / (s * s)).max(s * s / (side * side * a));
            ratio(row[0] * scale).max(ratio(row[row.len() - 1] * scale))
        };
        let mut end = i + 1;
        while end < sizes.len() && worst(&sizes[i..=end]) <= worst(&sizes[i..end]) {
            end += 1;
        }
        let row = &sizes[i..end];
        let sum = row.iter().sum::<f32>().max(f32::MIN_POSITIVE);
        let thick = sum * scale / side;
        let mut at = 0.0;
        for s in row {
            let len = side * s / sum;
            out.push(if area.width() >= area.height() {
                Rect::from_min_size(pos2(area.left(), area.top() + at), vec2(thick, len))
            } else {
                Rect::from_min_size(pos2(area.left() + at, area.top()), vec2(len, thick))
            });
            at += len;
        }
        if area.width() >= area.height() { area.min.x += thick } else { area.min.y += thick }
        i = end;
    }
    out
}

#[test]
fn areas_are_proportional_and_inside() {
    let area = Rect::from_min_size(pos2(10.0, 20.0), vec2(600.0, 400.0));
    let sizes = [50.0, 25.0, 10.0, 8.0, 4.0, 2.0, 1.0];
    let r = layout(&sizes, area);
    for (s, r) in sizes.iter().zip(&r) {
        assert!((r.area() - s * 2400.0).abs() < 5.0);
        assert!(area.expand(0.1).contains_rect(*r));
    }
}
