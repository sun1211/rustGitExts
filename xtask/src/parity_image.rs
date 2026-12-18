//! The layout measurement of `cargo xtask parity`: how two screenshots of the same screen differ in size and in where their
//! regions and controls are, in a way that font rendering and anti-aliasing do not move.
//!
//! Method (ported from the ShareX Rust parity tool, `docs/plan/v6/ui-parity/`):
//!
//! 1. **Boundaries.** A boundary is a long straight run of pixels whose colour changes across it: a panel edge, a divider, a
//!    card or field border, a button edge. Text strokes also change colour, but they are short (a glyph stem is at most a
//!    font size long), so only runs of at least `min_run` pixels count. The two edges of a thin line merge into one.
//! 2. **Content rows.** Everything that is not on a boundary and has a strong local contrast (text, icons) is "detail".
//!    Rows of detail inside one column region form bands: a band is one line of text or one row of controls. Only the
//!    vertical place and the extent of a band are compared, never its glyphs.
//!
//! Two pictures are compared edge-anchored: a boundary or a band matches when it sits at the same distance from the left
//! (top) edge or from the right (bottom) edge, so a window that is wider only for its content does not move the rest.

use image::RgbaImage;

/// The thresholds of the method; the report prints them so a result can be reproduced.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// A colour change across two neighbouring pixels counts as an edge from this channel difference.
    pub edge_t: i32,
    /// A boundary is at least this many pixels long (longer than any glyph stem at the sizes the apps use).
    pub min_run: usize,
    /// A boundary run may skip this many pixels (rounded corners, anti-aliased joins).
    pub gap: usize,
    /// Two boundaries of the same direction closer than this and overlapping are one (the two edges of a 1 px line).
    pub merge: usize,
    /// Two boundaries match when their positions differ by at most this many logical pixels.
    pub tol: usize,
    /// A boundary at least this long is "major" (a panel, card or column edge): its absence is listed and fails the layout.
    pub major: usize,
    /// Detail (text, icons) is a pixel whose contrast to a neighbour is at least this.
    pub detail_t: i32,
    /// Detail rows closer than this belong to one band.
    pub band_gap: usize,
    /// Two bands match when their vertical centres differ by at most this many logical pixels.
    pub band_tol: usize,
    /// Two sizes are equal when each side differs by at most this many logical pixels.
    pub size_tol: usize,
}

impl Default for Params {
    fn default() -> Self {
        Self {
            edge_t: 10,
            min_run: 24,
            gap: 2,
            merge: 2,
            tol: 4,
            major: 100,
            detail_t: 32,
            band_gap: 3,
            band_tol: 6,
            size_tol: 2,
        }
    }
}

/// The window colour `--window` (`#f6f8fa`) of the design system: what shows through a transparent pixel.
const WINDOW_COLOR: [u8; 3] = [246, 248, 250];

/// A picture in logical pixels, RGB.
pub struct Pic {
    /// Width in pixels.
    pub w: usize,
    /// Height in pixels.
    pub h: usize,
    px: Vec<[u8; 3]>,
}

impl Pic {
    /// Reads `image`, shrinking it by the integer device `scale` (a 2x screenshot is averaged 2x2 to logical pixels).
    pub fn from_rgba(image: &RgbaImage, scale: usize) -> Self {
        let scale = scale.max(1);
        let (w, h) = (image.width() as usize / scale, image.height() as usize / scale);
        let data = image.as_raw();
        let mut px = Vec::with_capacity(w * h);
        // Each logical pixel is the mean of its scale x scale block
        for y in 0..h {
            for x in 0..w {
                let mut sum = [0usize; 3];
                // The block of device pixels under this logical pixel
                for dy in 0..scale {
                    for dx in 0..scale {
                        let at = ((y * scale + dy) * image.width() as usize + x * scale + dx) * 4;
                        // Why: a transparent pixel is "not painted, the OS shows its material" (Electron's vibrancy
                        // sidebar); it is laid over the window colour like the design lays its translucent sidebar,
                        // instead of reading as black.
                        let alpha = data[at + 3] as usize;
                        for channel in 0..3 {
                            let over = (data[at + channel] as usize * alpha
                                + WINDOW_COLOR[channel] as usize * (255 - alpha)
                                + 127)
                                / 255;
                            sum[channel] += over;
                        }
                    }
                }
                let n = scale * scale;
                px.push([(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8]);
            }
        }
        Self { w, h, px }
    }

    /// A picture from raw pixels (tests).
    #[cfg(test)]
    pub fn from_fn(w: usize, h: usize, f: impl Fn(usize, usize) -> [u8; 3]) -> Self {
        let mut px = Vec::with_capacity(w * h);
        // Row by row, as the picture is stored
        for y in 0..h {
            for x in 0..w {
                px.push(f(x, y));
            }
        }
        Self { w, h, px }
    }

    /// The pixel at (x, y).
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        self.px[y * self.w + x]
    }
}

/// The largest channel difference of two pixels.
fn contrast(a: [u8; 3], b: [u8; 3]) -> i32 {
    (0..3)
        .map(|c| (i32::from(a[c]) - i32::from(b[c])).abs())
        .max()
        .unwrap_or(0)
}

/// A straight boundary: `pos` is the x of a vertical one (the y of a horizontal one), `a..b` the pixels it spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seg {
    /// Position across the boundary.
    pub pos: usize,
    /// First pixel along the boundary.
    pub a: usize,
    /// One past the last pixel along the boundary.
    pub b: usize,
}

impl Seg {
    /// Length along the boundary.
    pub fn len(&self) -> usize {
        self.b - self.a
    }
}

/// Every long straight boundary of a picture.
#[derive(Clone, Debug, Default)]
pub struct Boundaries {
    /// Boundaries between a left and a right colour (`pos` = x).
    pub vertical: Vec<Seg>,
    /// Boundaries between an upper and a lower colour (`pos` = y).
    pub horizontal: Vec<Seg>,
}

/// Runs of `true` along one line, skipping gaps of up to `gap` pixels, kept when at least `min_run` long.
fn runs(line: impl Iterator<Item = bool>, gap: usize, min_run: usize) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut open: Option<(usize, usize)> = None;
    let mut length = 0;
    // Walk the line; `open` holds the run in progress as (first, last true)
    for (i, on) in line.enumerate() {
        length = i + 1;
        // An edge pixel starts or extends the run
        if on {
            open = Some(open.map_or((i, i), |(first, _)| (first, i)));
        } else if let Some((first, last)) = open {
            // A gap longer than allowed ends the run
            if i - last > gap {
                // Only long runs are boundaries; short ones are glyph strokes
                if last + 1 - first >= min_run {
                    found.push((first, last + 1));
                }
                open = None;
            }
        }
    }
    // A run that reaches the end of the line
    if let Some((first, last)) = open {
        // The same length rule as above
        if last + 1 - first >= min_run && length > 0 {
            found.push((first, last + 1));
        }
    }
    found
}

/// Merges boundaries of one direction that lie within `merge` pixels of each other and overlap along their length.
fn merge_segs(mut segs: Vec<Seg>, merge: usize) -> Vec<Seg> {
    segs.sort_by_key(|s| (s.pos, s.a));
    let mut out: Vec<Seg> = Vec::new();
    // Each boundary joins the first kept one that is close and overlaps by half of the shorter
    for s in segs {
        let joined = out.iter_mut().find(|m| {
            let overlap = m.b.min(s.b).saturating_sub(m.a.max(s.a));
            s.pos.abs_diff(m.pos) <= merge && overlap * 2 >= m.len().min(s.len())
        });
        // A close overlapping boundary absorbs this one: the union of their spans
        if let Some(m) = joined {
            m.a = m.a.min(s.a);
            m.b = m.b.max(s.b);
        } else {
            out.push(s);
        }
    }
    out
}

/// Finds the boundaries of `pic`.
pub fn boundaries(pic: &Pic, p: &Params) -> Boundaries {
    let mut vertical = Vec::new();
    // A vertical boundary sits between column x - 1 and x: scan down each column pair
    for x in 1..pic.w {
        let edge = (0..pic.h).map(|y| contrast(pic.at(x - 1, y), pic.at(x, y)) >= p.edge_t);
        // Each long run is one vertical boundary
        for (a, b) in runs(edge, p.gap, p.min_run) {
            vertical.push(Seg { pos: x, a, b });
        }
    }
    let mut horizontal = Vec::new();
    // A horizontal boundary sits between row y - 1 and y: scan along each row pair
    for y in 1..pic.h {
        let edge = (0..pic.w).map(|x| contrast(pic.at(x, y - 1), pic.at(x, y)) >= p.edge_t);
        // Each long run is one horizontal boundary
        for (a, b) in runs(edge, p.gap, p.min_run) {
            horizontal.push(Seg { pos: y, a, b });
        }
    }
    // A boundary within 2 px of the picture's own edge is the window's frame or the crop, not a layout boundary
    let inside = |s: &Seg, dim: usize| s.pos > 2 && s.pos + 2 < dim;
    let mut found = Boundaries {
        vertical: merge_segs(vertical, p.merge),
        horizontal: merge_segs(horizontal, p.merge),
    };
    found.vertical.retain(|s| inside(s, pic.w));
    found.horizontal.retain(|s| inside(s, pic.h));
    found
}

/// Whether the position and extent of `e` (in a picture of `e_dim`) and `r` (in `r_dim`) agree. A dimension is
/// `(across, along)`: for a vertical boundary the picture's width and height.
fn seg_agrees(e: &Seg, r: &Seg, e_dim: (usize, usize), r_dim: (usize, usize), tol: usize) -> bool {
    // Same distance from the near edge, or from the far edge
    let near = e.pos.abs_diff(r.pos) <= tol;
    let far = (e_dim.0 as i64 - e.pos as i64).abs_diff(r_dim.0 as i64 - r.pos as i64) <= tol as u64;
    // Overlap of the spans, measured from the start or from the end, against the longer of the two
    let longest = e.len().max(r.len()).max(1);
    let from_start = e.b.min(r.b).saturating_sub(e.a.max(r.a));
    let from_end = (e_dim.1 - e.a)
        .min(r_dim.1 - r.a)
        .saturating_sub((e_dim.1 - e.b).max(r_dim.1 - r.b));
    let spans = from_start * 10 >= longest * 6 || from_end * 10 >= longest * 6;
    (near || far) && spans
}

/// The result of comparing the boundaries of two pictures.
#[derive(Clone, Debug, Default)]
pub struct BoundaryReport {
    /// Share (0..1) of the Electron boundary length that Rust has too.
    pub recall: f64,
    /// Share (0..1) of the Rust boundary length that Electron has too.
    pub precision: f64,
    /// Major Electron boundaries Rust lacks, as sentences.
    pub missing: Vec<String>,
    /// Major Rust boundaries Electron lacks, as sentences.
    pub extra: Vec<String>,
    /// Boundaries counted in Electron and in Rust.
    pub counts: (usize, usize),
}

/// A sentence for a boundary with the nearest one of the other picture (same direction, overlapping span).
fn describe(name: &str, s: &Seg, near: Option<&Seg>, vertical: bool, from: &str, to: &str) -> String {
    // A vertical boundary is named by its x and spans y; a horizontal one the other way round
    let (axis, span) = if vertical { ("x", "y") } else { ("y", "x") };
    let own = format!(
        "{name} boundary {axis}={} ({span} {}-{}) in {from}",
        s.pos, s.a, s.b
    );
    // The nearest counterpart tells how far off the boundary is, or that there is none
    match near {
        Some(n) => format!(
            "{own}; nearest in {to}: {axis}={} (off by {})",
            n.pos,
            n.pos.abs_diff(s.pos)
        ),
        None => format!("{own}; nothing near it in {to}"),
    }
}

/// Compares the boundaries of Electron picture `e` and Rust picture `r`.
pub fn compare_boundaries(
    e: &Boundaries,
    e_dim: (usize, usize),
    r: &Boundaries,
    r_dim: (usize, usize),
    p: &Params,
) -> BoundaryReport {
    let mut total = [0usize; 2];
    let mut covered = [0usize; 2];
    let mut missing: Vec<(usize, String)> = Vec::new();
    let mut extra: Vec<(usize, String)> = Vec::new();
    // Vertical boundaries compare (width, height); horizontal ones (height, width)
    for vertical in [true, false] {
        // The two lists of this direction
        let (es, rs) = if vertical {
            (&e.vertical, &r.vertical)
        } else {
            (&e.horizontal, &r.horizontal)
        };
        // The picture sizes in the same order: across the boundary, then along it
        let (ed, rd) = if vertical {
            (e_dim, r_dim)
        } else {
            ((e_dim.1, e_dim.0), (r_dim.1, r_dim.0))
        };
        // Which Rust boundary is nearest to an Electron one (overlapping spans), for the sentence
        let nearest = |s: &Seg, others: &[Seg]| {
            others
                .iter()
                .filter(|o| o.b.min(s.b).saturating_sub(o.a.max(s.a)) > 0)
                .min_by_key(|o| o.pos.abs_diff(s.pos))
                .copied()
        };
        // Every Electron boundary: covered when some Rust boundary agrees
        for s in es {
            total[0] += s.len();
            // A Rust boundary that agrees covers it
            if rs.iter().any(|o| seg_agrees(s, o, ed, rd, p.tol)) {
                covered[0] += s.len();
            } else if s.len() >= p.major {
                // A long boundary with no counterpart is listed
                missing.push((
                    s.len(),
                    describe(
                        // The direction as a word for the sentence
                        if vertical { "vertical" } else { "horizontal" },
                        s,
                        nearest(s, rs).as_ref(),
                        vertical,
                        "Electron",
                        "Rust",
                    ),
                ));
            }
        }
        // Every Rust boundary: covered when some Electron boundary agrees
        for s in rs {
            total[1] += s.len();
            // An Electron boundary that agrees covers it
            if es.iter().any(|o| seg_agrees(o, s, ed, rd, p.tol)) {
                covered[1] += s.len();
            } else if s.len() >= p.major {
                // A long boundary with no counterpart is listed
                extra.push((
                    s.len(),
                    describe(
                        // The direction as a word for the sentence
                        if vertical { "vertical" } else { "horizontal" },
                        s,
                        nearest(s, es).as_ref(),
                        vertical,
                        "Rust",
                        "Electron",
                    ),
                ));
            }
        }
    }
    // The longest boundaries first: they are the layout, the short ones are details of a control
    missing.sort_by_key(|m| std::cmp::Reverse(m.0));
    extra.sort_by_key(|m| std::cmp::Reverse(m.0));
    // A picture with no boundary at all is matched by one with none (share 1)
    let share = |c: usize, t: usize| if t == 0 { 1.0 } else { c as f64 / t as f64 };
    BoundaryReport {
        recall: share(covered[0], total[0]),
        precision: share(covered[1], total[1]),
        missing: missing.into_iter().map(|m| m.1).collect(),
        extra: extra.into_iter().map(|m| m.1).collect(),
        counts: (
            e.vertical.len() + e.horizontal.len(),
            r.vertical.len() + r.horizontal.len(),
        ),
    }
}

/// One line of detail (text or a row of controls) inside a column region.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    /// First row.
    pub y0: usize,
    /// One past the last row.
    pub y1: usize,
    /// First column of the detail.
    pub x0: usize,
    /// One past the last column of the detail.
    pub x1: usize,
}

/// The column regions of a picture: its full-height vertical boundaries split it into regions `(x0, x1)`.
pub fn regions(b: &Boundaries, w: usize, h: usize, p: &Params) -> Vec<(usize, usize)> {
    // A split is a vertical boundary that spans at least 60 % of the height and is not at the picture's edge
    let mut xs: Vec<usize> = b
        .vertical
        .iter()
        .filter(|s| s.len() * 10 >= h * 6 && s.pos > 3 && s.pos + 3 < w)
        .map(|s| s.pos)
        .collect();
    xs.sort_unstable();
    // Splits within the boundary tolerance of the previous one are the same divider (a scrollbar edge next to it, or the
    // divider itself 4 px off): the same distance at which two boundaries match, so a match never changes the columns
    xs.dedup_by(|a, b| a.abs_diff(*b) <= p.tol);
    let mut out = Vec::new();
    let mut start = 0;
    // Each split closes the region before it
    for x in xs {
        out.push((start, x));
        start = x;
    }
    out.push((start, w));
    out
}

/// The bands of detail in region `(x0, x1)` of `pic`, top to bottom, ignoring pixels on a boundary.
pub fn bands(pic: &Pic, b: &Boundaries, region: (usize, usize), p: &Params) -> Vec<Band> {
    // Pixels on or next to a boundary are structure, not detail
    let mut structure = vec![false; pic.w * pic.h];
    // A vertical boundary marks its column and its neighbours along its span
    for s in &b.vertical {
        for y in s.a..s.b {
            for x in s.pos.saturating_sub(2)..(s.pos + 2).min(pic.w) {
                structure[y * pic.w + x] = true;
            }
        }
    }
    // A horizontal boundary marks its row and its neighbours along its span
    for s in &b.horizontal {
        for y in s.pos.saturating_sub(2)..(s.pos + 2).min(pic.h) {
            for x in s.a..s.b {
                structure[y * pic.w + x] = true;
            }
        }
    }
    let (x_start, x_end) = (region.0 + 2, region.1.saturating_sub(2));
    // Per row: how many detail pixels, and where the detail starts and ends
    let mut rows: Vec<(usize, usize, usize)> = vec![(0, usize::MAX, 0); pic.h];
    // A detail pixel contrasts strongly with its left or upper neighbour
    for y in 1..pic.h {
        for x in x_start.max(1)..x_end.min(pic.w) {
            // Structure is not detail
            if structure[y * pic.w + x] {
                continue;
            }
            let strong =
                contrast(pic.at(x, y), pic.at(x - 1, y)).max(contrast(pic.at(x, y), pic.at(x, y - 1)));
            // Only strong contrast is text or an icon
            if strong >= p.detail_t {
                let row = &mut rows[y];
                row.0 += 1;
                row.1 = row.1.min(x);
                row.2 = row.2.max(x + 1);
            }
        }
    }
    let mut out: Vec<Band> = Vec::new();
    let mut current: Option<(Band, usize)> = None;
    // Rows with detail are grouped; a gap longer than `band_gap` closes the band
    for (y, (count, first, last)) in rows.iter().enumerate() {
        // A row with at least two detail pixels is an ink row
        if *count >= 2 {
            // Extend the open band, or start one
            current = Some(match current {
                // The band grows down and sideways
                Some((band, ink)) => (
                    Band {
                        y0: band.y0,
                        y1: y + 1,
                        x0: band.x0.min(*first),
                        x1: band.x1.max(*last),
                    },
                    ink + count,
                ),
                // A new band starts here
                None => (
                    Band {
                        y0: y,
                        y1: y + 1,
                        x0: *first,
                        x1: *last,
                    },
                    *count,
                ),
            });
        } else if let Some((band, ink)) = current {
            // The gap is too long: the band is finished
            if y + 1 - band.y1 > p.band_gap {
                // Specks (a lone dot, a stray pixel) are not a line of text
                if band.y1 - band.y0 >= 5 && ink >= 12 {
                    out.push(band);
                }
                current = None;
            }
        }
    }
    // A band that reaches the bottom of the region
    if let Some((band, ink)) = current {
        // The same rule against specks
        if band.y1 - band.y0 >= 5 && ink >= 12 {
            out.push(band);
        }
    }
    // A band that touches the picture's top or bottom edge is a window corner or content cut by the picture, not layout
    out.retain(|b| b.y0 > 2 && b.y1 + 2 < pic.h);
    out
}

/// The result of comparing the content rows of two pictures.
#[derive(Clone, Debug, Default)]
pub struct BandReport {
    /// Bands in Electron and in Rust.
    pub counts: (usize, usize),
    /// Bands that match by vertical place.
    pub matched: usize,
    /// Rows both pictures have but at a different height, as sentences (Electron y -> Rust y).
    pub moved: Vec<String>,
    /// Electron bands with no Rust band anywhere near, as sentences.
    pub missing: Vec<String>,
    /// Rust bands with no Electron band anywhere near, as sentences.
    pub extra: Vec<String>,
    /// Largest vertical offset among matched bands (Rust minus Electron, signed, by centre).
    pub worst_offset: i32,
    /// Mean vertical offset among matched bands.
    pub mean_offset: f64,
    /// Matched bands whose left and right edges both moved more than the tolerance (neither side anchored).
    pub shifted_sideways: usize,
    /// Whether the two pictures split into the same number of column regions.
    pub same_columns: bool,
}

/// The vertical centre of a band.
fn centre(b: &Band) -> i32 {
    (b.y0 + b.y1) as i32 / 2
}

/// Pairs the bands of two lists in order: bands whose centres are within `tol` are a pair; of two bands that are further
/// apart, the higher one has no partner. Returns the pairs and the indices left over on each side.
fn pair_in_order(e: &[Band], r: &[Band], tol: usize) -> (Vec<(usize, usize)>, Vec<usize>, Vec<usize>) {
    let (mut pairs, mut left_e, mut left_r) = (Vec::new(), Vec::new(), Vec::new());
    let (mut i, mut j) = (0, 0);
    // Walk both lists in order: equal centres pair up, the one that is higher up is the one the other lacks
    while i < e.len() && j < r.len() {
        let delta = centre(&r[j]) - centre(&e[i]);
        // Within the tolerance: the same row
        if delta.unsigned_abs() as usize <= tol {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if delta > 0 {
            // The Rust band is lower: the Electron band has no partner here
            left_e.push(i);
            i += 1;
        } else {
            // The Rust band is higher: it has no partner here
            left_r.push(j);
            j += 1;
        }
    }
    // What is left on either side has no partner
    left_e.extend(i..e.len());
    left_r.extend(j..r.len());
    (pairs, left_e, left_r)
}

/// How far (px) a row may have moved and still be "the same row, moved" rather than missing and extra.
const MOVED_TOL: usize = 48;

/// Compares the content rows of Electron `e` and Rust `r`, region by region, from their boundaries.
pub fn compare_bands(e: &Pic, eb: &Boundaries, r: &Pic, rb: &Boundaries, p: &Params) -> BandReport {
    let (er, rr) = (regions(eb, e.w, e.h, p), regions(rb, r.w, r.h, p));
    let same_columns = er.len() == rr.len();
    // Different column counts cannot be paired: each picture is then one region
    let pairs: Vec<((usize, usize), (usize, usize))> = if same_columns {
        er.iter().copied().zip(rr.iter().copied()).collect()
    } else {
        vec![((0, e.w), (0, r.w))]
    };
    let mut report = BandReport {
        same_columns,
        ..BandReport::default()
    };
    let mut offsets: Vec<i32> = Vec::new();
    // Each pair of regions is compared on its own
    for (n, (e_region, r_region)) in pairs.iter().enumerate() {
        let (e_bands, r_bands) = (bands(e, eb, *e_region, p), bands(r, rb, *r_region, p));
        report.counts.0 += e_bands.len();
        report.counts.1 += r_bands.len();
        // Pass 1: rows at the same height
        let (same, left_e, left_r) = pair_in_order(&e_bands, &r_bands, p.band_tol);
        // Each pair: how far apart in height, and whether the row kept its place from the left or the right edge
        for (i, j) in same {
            let delta = centre(&r_bands[j]) - centre(&e_bands[i]);
            report.matched += 1;
            offsets.push(delta);
            // Left or right edge, measured from the region's own edges: one of them should agree
            let left = (r_bands[j].x0 as i32 - r_region.0 as i32 - (e_bands[i].x0 as i32 - e_region.0 as i32))
                .unsigned_abs() as usize;
            let right =
                (r_region.1 as i32 - r_bands[j].x1 as i32 - (e_region.1 as i32 - e_bands[i].x1 as i32))
                    .unsigned_abs() as usize;
            // Neither edge is where it was: the row moved sideways
            if left.min(right) > p.band_tol * 2 {
                report.shifted_sideways += 1;
            }
        }
        // Pass 2: of the rows left over, those that are in the same order but further off are "moved"
        let (rest_e, rest_r): (Vec<Band>, Vec<Band>) = (
            left_e.iter().map(|i| e_bands[*i]).collect(),
            left_r.iter().map(|j| r_bands[*j]).collect(),
        );
        let (moved, gone, new) = pair_in_order(&rest_e, &rest_r, MOVED_TOL);
        // A moved row names both heights and the signed distance
        for (i, j) in moved {
            let (a, b) = (&rest_e[i], &rest_r[j]);
            report.moved.push(format!(
                "region {n}: row at y={}-{} (x {}-{}) in Electron is at y={}-{} (x {}-{}) in Rust ({:+} px)",
                a.y0,
                a.y1,
                a.x0,
                a.x1,
                b.y0,
                b.y1,
                b.x0,
                b.x1,
                centre(b) - centre(a)
            ));
        }
        // What has no partner even that far away is missing or extra
        for i in gone {
            let a = &rest_e[i];
            report.missing.push(format!(
                "region {n}: Electron row y={}-{} (x {}-{}) has no Rust row near it",
                a.y0, a.y1, a.x0, a.x1
            ));
        }
        // Rust rows that have no Electron row even this far away
        for j in new {
            let b = &rest_r[j];
            report.extra.push(format!(
                "region {n}: Rust row y={}-{} (x {}-{}) has no Electron row near it",
                b.y0, b.y1, b.x0, b.x1
            ));
        }
    }
    // The offsets say how far the rows that do match are from each other
    report.worst_offset = offsets.iter().copied().max_by_key(|o| o.abs()).unwrap_or(0);
    // The mean of the offsets, 0 when no row matched
    report.mean_offset = if offsets.is_empty() {
        0.0
    } else {
        offsets.iter().map(|o| f64::from(*o)).sum::<f64>() / offsets.len() as f64
    };
    report
}

/// The verdict on one picture pair.
#[derive(Clone, Debug)]
pub struct Verdict {
    /// Both sizes in logical pixels, Electron then Rust.
    pub sizes: ((usize, usize), (usize, usize)),
    /// The sizes are equal within `size_tol`.
    pub size_ok: bool,
    /// The boundaries and rows agree.
    pub layout_ok: bool,
    /// Boundary comparison.
    pub boundaries: BoundaryReport,
    /// Row comparison.
    pub bands: BandReport,
    /// Every difference found, as sentences (empty when everything agrees).
    pub differences: Vec<String>,
}

/// Measures one pair: size, boundaries, content rows.
pub fn measure(e: &Pic, r: &Pic, p: &Params) -> (Verdict, Boundaries, Boundaries) {
    let (eb, rb) = (boundaries(e, p), boundaries(r, p));
    let boundary = compare_boundaries(&eb, (e.w, e.h), &rb, (r.w, r.h), p);
    let rows = compare_bands(e, &eb, r, &rb, p);
    let size_ok = e.w.abs_diff(r.w) <= p.size_tol && e.h.abs_diff(r.h) <= p.size_tol;
    let mut differences = Vec::new();
    // 1. The window size
    if !size_ok {
        differences.push(format!("size: Electron {}x{}, Rust {}x{}", e.w, e.h, r.w, r.h));
    }
    // 2. Column structure
    if !rows.same_columns {
        differences.push(format!(
            "the pictures split into a different number of columns ({} vs {} full-height boundaries)",
            regions(&eb, e.w, e.h, p).len() - 1,
            regions(&rb, r.w, r.h, p).len() - 1
        ));
    }
    differences.extend(boundary.missing.iter().cloned());
    differences.extend(boundary.extra.iter().cloned());
    // Both shares of the boundary length (by recall and by precision) must reach 90 %
    let shares_ok = boundary.recall >= 0.9 && boundary.precision >= 0.9;
    // Minor boundaries (field and button edges, each under `major`) that differ can add up to under 90 % without being listed
    // one by one: the verdict then says the shares, so it always has a reason
    if !shares_ok {
        differences.push(format!(
            "boundary length: {:.0} % of Electron's is in Rust, {:.0} % of Rust's is in Electron (each must be at least 90 %)",
            boundary.recall * 100.0,
            boundary.precision * 100.0
        ));
    }
    differences.extend(rows.moved.iter().cloned());
    differences.extend(rows.missing.iter().cloned());
    differences.extend(rows.extra.iter().cloned());
    // 3. Rows that match but sit at a different height
    if rows.worst_offset.unsigned_abs() as usize > p.band_tol / 2 && rows.matched > 0 {
        differences.push(format!(
            "matched rows are off vertically by {:+.1} px on average, worst {:+}",
            rows.mean_offset, rows.worst_offset
        ));
    }
    // 4. Rows that match but moved sideways
    if rows.shifted_sideways > 0 {
        differences.push(format!(
            "{} matched row(s) moved sideways by more than {} px",
            rows.shifted_sideways,
            p.band_tol * 2
        ));
    }
    // The layout agrees when nearly all boundary length matches both ways, no major boundary is lost, the rows line up and the
    // columns agree. 90 % (not 100 %) of the boundary length: a boundary seen in one picture and missed in the other by a few
    // levels of contrast is noise, which the control (one screen in its two themes) shows. Rows get no such allowance: a
    // control row that only one picture has (or that sits further off than the row tolerance) is a control not in its place
    let unpaired = rows.moved.len() + rows.missing.len() + rows.extra.len();
    let rows_ok = unpaired == 0 && rows.same_columns && rows.shifted_sideways * 4 <= rows.matched.max(1);
    let layout_ok = shares_ok
        && boundary.missing.is_empty()
        && boundary.extra.is_empty()
        && rows_ok
        && rows.worst_offset.unsigned_abs() as usize <= p.band_tol;
    (
        Verdict {
            sizes: ((e.w, e.h), (r.w, r.h)),
            size_ok,
            layout_ok,
            boundaries: boundary,
            bands: rows,
            differences,
        },
        eb,
        rb,
    )
}

/// Draws the boundaries (vertical magenta, horizontal cyan) and the content rows (green ticks on the left edge) over a copy
/// of the picture, as RGBA, so the method's reading of a picture can be looked at.
pub fn overlay(pic: &Pic, b: &Boundaries, rows: &[Band]) -> Result<RgbaImage, String> {
    let mut data = Vec::with_capacity(pic.w * pic.h * 4);
    // Start from the picture, dimmed so the marks stand out
    for p in &pic.px {
        data.extend_from_slice(&[p[0] / 2 + 64, p[1] / 2 + 64, p[2] / 2 + 64, 255]);
    }
    let mut put = |x: usize, y: usize, c: [u8; 3]| {
        // Marks outside the picture are dropped
        if x < pic.w && y < pic.h {
            let at = (y * pic.w + x) * 4;
            data[at..at + 3].copy_from_slice(&c);
        }
    };
    // Vertical boundaries
    for s in &b.vertical {
        for y in s.a..s.b {
            put(s.pos, y, [255, 0, 200]);
        }
    }
    // Horizontal boundaries
    for s in &b.horizontal {
        for x in s.a..s.b {
            put(x, s.pos, [0, 200, 255]);
        }
    }
    // Content rows: a green tick at the left of each band
    for band in rows {
        for y in band.y0..band.y1 {
            for x in 0..3 {
                put(x, y, [0, 200, 0]);
            }
        }
    }
    RgbaImage::from_raw(pic.w as u32, pic.h as u32, data).ok_or_else(|| "bad overlay size".to_owned())
}

#[cfg(test)]
mod tests {
    /// The reference sidebar is transparent in the Electron capture (the OS draws its material behind it). A transparent
    /// pixel must read as the window colour `#f6f8fa` the design lays under a translucent sidebar, not as black; a
    /// half-transparent separator `rgba(209,217,224,.55)` reads as that colour over the window colour.
    #[test]
    fn transparent_pixels_read_as_the_window_colour() {
        let image = RgbaImage::from_fn(2, 1, |x, _| {
            if x == 0 {
                image::Rgba([0, 0, 0, 0])
            } else {
                image::Rgba([209, 217, 224, 140])
            }
        });
        let pic = Pic::from_rgba(&image, 1);
        assert_eq!(pic.at(0, 0), [246, 248, 250]);
        assert_eq!(pic.at(1, 0), [226, 231, 236]);
    }

    use super::*;

    const BG: [u8; 3] = [20, 22, 28];
    const PANEL: [u8; 3] = [34, 38, 48];
    const INK: [u8; 3] = [230, 232, 238];

    /// A window with a sidebar of `rail` px, a divider, and rows of "text" at `first_row` + n * 36. `glyph_jitter` shifts
    /// every glyph block by a pixel or two and changes its width, as a different font would.
    fn window(w: usize, h: usize, rail: usize, first_row: usize, glyph_jitter: usize) -> Pic {
        Pic::from_fn(w, h, |x, y| {
            // The sidebar is a panel colour with its right edge as the divider
            if x < rail {
                // Sidebar rows of text every 32 px
                return if y % 32 < 8
                    && y > 40
                    && x > 14
                    && x < 14 + 80 + glyph_jitter * 3
                    && (x + glyph_jitter) % 5 < 3
                {
                    INK
                } else {
                    PANEL
                };
            }
            // Content rows of text: 10 px tall blocks with gaps, widths that depend on the font
            let row = y.wrapping_sub(first_row);
            // A block of ink in the row's slots, its width and phase depend on the font
            if y >= first_row
                && row % 36 < 10
                && x > rail + 40
                && x < rail + 40 + 220 + glyph_jitter * 7
                && (x + row / 36 + glyph_jitter) % 6 < 4
            {
                // Ink here
                return INK;
            }
            BG
        })
    }

    /// The same layout drawn with a different font (glyph blocks moved and resized) is a match: font noise is ignored.
    #[test]
    fn font_differences_do_not_change_the_verdict() {
        let p = Params::default();
        let (v, _, _) = measure(&window(900, 700, 236, 120, 0), &window(900, 700, 236, 121, 2), &p);
        assert!(v.size_ok);
        assert!(v.layout_ok, "differences: {:?}", v.differences);
    }

    /// A sidebar 40 px wider is a boundary that does not match, and the sentence says by how much.
    #[test]
    fn a_wider_sidebar_is_reported() {
        let p = Params::default();
        let (v, _, _) = measure(&window(900, 700, 236, 120, 0), &window(900, 700, 276, 120, 0), &p);
        assert!(!v.layout_ok);
        assert!(
            v.differences
                .iter()
                .any(|d| d.contains("x=236") && d.contains("off by 40")),
            "{:?}",
            v.differences
        );
    }

    /// Content rows that start 14 px lower do not match their Electron rows.
    #[test]
    fn rows_that_start_lower_are_reported() {
        let p = Params::default();
        let (v, _, _) = measure(&window(900, 700, 236, 120, 0), &window(900, 700, 236, 134, 0), &p);
        assert!(!v.layout_ok);
        // The rows are found again 14 px lower, and the sentence says by how much
        assert!(
            v.differences.iter().any(|d| d.contains("(+14 px)")),
            "{:?}",
            v.differences
        );
    }

    /// A different window size is its own difference, and the sentence names both sizes.
    #[test]
    fn a_different_size_is_reported() {
        let p = Params::default();
        let (v, _, _) = measure(
            &window(900, 720, 236, 120, 0),
            &window(1000, 700, 236, 120, 0),
            &p,
        );
        assert!(!v.size_ok);
        assert!(
            v.differences
                .iter()
                .any(|d| d.contains("Electron 900x720, Rust 1000x700")),
            "{:?}",
            v.differences
        );
    }

    /// A glyph-sized stroke is not a boundary, a long line is, and the two edges of a thin line are one boundary.
    #[test]
    fn only_long_runs_are_boundaries() {
        let p = Params::default();
        // A 12 px tall stroke (a glyph stem) and a 60 px tall 2 px line
        let pic = Pic::from_fn(100, 100, |x, y| {
            // A glyph-stem stroke and the 2 px wide line
            if (x == 10 && y < 12) || ((x == 50 || x == 51) && (10..70).contains(&y)) {
                INK
            } else {
                BG
            }
        });
        let found = boundaries(&pic, &p);
        assert_eq!(found.vertical.len(), 1, "{:?}", found.vertical);
        assert_eq!((found.vertical[0].a, found.vertical[0].b), (10, 70));
    }
}
