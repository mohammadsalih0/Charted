//! Finds a sheet of paper in a photo: the largest bright area on a darker
//! background. It gives up (`None`) rather than guess.

/// Longest side of the small copy that is searched.
const SIDE: u32 = 320;

/// Corners as fractions of the image: top left, top right, bottom right, bottom left.
pub type Quad = [(f32, f32); 4];

/// The page in a PNG or JPEG, if one stands out clearly.
pub fn find_page(bytes: &[u8]) -> Option<Quad> {
    let small = image::load_from_memory(bytes).ok()?.thumbnail(SIDE, SIDE).to_luma8();
    let (w, h) = (small.width() as usize, small.height() as usize);
    if w < 16 || h < 16 {
        return None;
    }
    let pixels = small.into_raw();
    let cut = otsu(&pixels)?;
    let page = largest(w, h, |i| pixels[i] > cut);
    // Printing leaves holes in the page: whatever the outside cannot reach is page.
    let mut outside = vec![false; w * h];
    let mut stack: Vec<usize> = (0..w * h)
        .filter(|&i| (i % w == 0 || i % w == w - 1 || i / w == 0 || i / w == h - 1) && !page[i])
        .collect();
    for &i in &stack {
        outside[i] = true;
    }
    while let Some(i) = stack.pop() {
        for n in neighbours(i, w, h) {
            if !page[n] && !outside[n] {
                outside[n] = true;
                stack.push(n);
            }
        }
    }
    // Pixel corners that reach furthest towards each corner of the image.
    let mut best = [(f32::MIN, (0.0, 0.0)); 4];
    let mut area = 0usize;
    for i in (0..w * h).filter(|&i| !outside[i]) {
        area += 1;
        let (x, y) = ((i % w) as f32, (i / w) as f32);
        for (slot, (dx, dy)) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].into_iter().enumerate() {
            let p: (f32, f32) = (x + dx, y + dy);
            let score = p.0 * (2.0 * dx - 1.0) + p.1 * (2.0 * dy - 1.0);
            if score > best[slot].0 {
                best[slot] = (score, p);
            }
        }
    }
    let q = best.map(|b| b.1);
    let mut twice = 0.0;
    for i in 0..4 {
        let (a, b, c) = (q[i], q[(i + 1) % 4], q[(i + 2) % 4]);
        if (b.0 - a.0) * (c.1 - b.1) - (b.1 - a.1) * (c.0 - b.0) <= 0.0 {
            return None;
        }
        twice += a.0 * b.1 - b.0 * a.1;
    }
    let share = twice / 2.0 / (w * h) as f32;
    let fill = area as f32 / (twice / 2.0);
    // Too small is not the page; nearly everything means there is nothing to cut.
    // A poor fit means the bright area is not a four-sided sheet.
    if !(0.2..=0.97).contains(&share) || !(0.9..=1.1).contains(&fill) {
        return None;
    }
    Some(q.map(|(x, y)| (x / w as f32, y / h as f32)))
}

/// The grey level that best splits dark from bright; `None` if they barely differ.
fn otsu(pixels: &[u8]) -> Option<u8> {
    let mut counts = [0u64; 256];
    for &p in pixels {
        counts[p as usize] += 1;
    }
    let total = pixels.len() as f64;
    let sum: f64 = counts.iter().enumerate().map(|(v, &c)| v as f64 * c as f64).sum();
    let (mut n, mut s, mut best) = (0.0, 0.0, (0.0, 0u8, 0.0));
    for (level, &count) in counts.iter().enumerate() {
        n += count as f64;
        s += level as f64 * count as f64;
        if n == 0.0 || n == total {
            continue;
        }
        let gap = (sum - s) / (total - n) - s / n;
        let score = n * (total - n) * gap * gap;
        if score > best.0 {
            best = (score, level as u8, gap);
        }
    }
    (best.2 >= 40.0).then_some(best.1)
}

fn neighbours(i: usize, w: usize, h: usize) -> impl Iterator<Item = usize> {
    let (x, y) = (i % w, i / w);
    [
        (x > 0).then(|| i - 1),
        (x + 1 < w).then(|| i + 1),
        (y > 0).then(|| i - w),
        (y + 1 < h).then(|| i + w),
    ]
    .into_iter()
    .flatten()
}

/// The largest connected area of pixels that pass `bright`.
fn largest(w: usize, h: usize, bright: impl Fn(usize) -> bool) -> Vec<bool> {
    let mut label = vec![0u32; w * h];
    let (mut next, mut best) = (0, (0usize, 0u32));
    for start in 0..w * h {
        if label[start] != 0 || !bright(start) {
            continue;
        }
        next += 1;
        label[start] = next;
        let (mut stack, mut size) = (vec![start], 0);
        while let Some(i) = stack.pop() {
            size += 1;
            for n in neighbours(i, w, h) {
                if label[n] == 0 && bright(n) {
                    label[n] = next;
                    stack.push(n);
                }
            }
        }
        if size > best.0 {
            best = (size, next);
        }
    }
    label.into_iter().map(|l| best.1 != 0 && l == best.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sheet with dark lines of "text" on a darker table, as a PNG.
    fn photo(corners: [(f32, f32); 4], table: u8, paper: u8) -> Vec<u8> {
        let img = image::GrayImage::from_fn(600, 800, |x, y| {
            let inside = (0..4).all(|i| {
                let (a, b) = (corners[i], corners[(i + 1) % 4]);
                (b.0 - a.0) * (y as f32 - a.1) - (b.1 - a.1) * (x as f32 - a.0) >= 0.0
            });
            let ink = y % 40 < 8 && (200..400).contains(&x);
            image::Luma([if !inside { table } else if ink { table } else { paper }])
        });
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageOutputFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn finds_a_slanted_sheet() {
        let sheet = [(90.0, 80.0), (520.0, 130.0), (500.0, 720.0), (60.0, 690.0)];
        let found = find_page(&photo(sheet, 50, 220)).unwrap();
        for (f, s) in found.iter().zip(sheet) {
            assert!((f.0 - s.0 / 600.0).abs() < 0.02 && (f.1 - s.1 / 800.0).abs() < 0.02, "{found:?}");
        }
    }

    #[test]
    fn gives_up_without_a_clear_sheet() {
        let full = [(0.0, 0.0), (600.0, 0.0), (600.0, 800.0), (0.0, 800.0)];
        assert_eq!(find_page(&photo(full, 50, 220)), None);
        let sheet = [(90.0, 80.0), (520.0, 130.0), (500.0, 720.0), (60.0, 690.0)];
        assert_eq!(find_page(&photo(sheet, 200, 215)), None);
        assert_eq!(find_page(b"not an image"), None);
    }
}
