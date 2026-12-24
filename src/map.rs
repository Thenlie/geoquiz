//! Projection, viewport and software rasterizer for the world map.

use crate::data::Country;

/// Latitude range shown. Cuts off Antarctica and the empty Arctic Ocean.
const LAT_TOP: f64 = 84.0;
const LAT_BOTTOM: f64 = -58.0;

pub const MIN_ZOOM: f32 = 1.0;
pub const MAX_ZOOM: f32 = 80.0;

pub const OCEAN: [u8; 3] = [16, 24, 40];
pub const BORDER: [u8; 3] = [12, 16, 26];
pub const HIDDEN: [u8; 3] = [78, 86, 104];
pub const INACTIVE: [u8; 3] = [50, 56, 68];
pub const FOUND: [u8; 3] = [62, 168, 98];
pub const LAST_FOUND: [u8; 3] = [140, 232, 150];
pub const MISSED: [u8; 3] = [214, 72, 66];
/// Marker fill for unfound tiny countries: lighter than land so it stands out.
const HIDDEN_MARKER: [u8; 3] = [132, 142, 164];

/// Miller cylindrical projection. Returns map units with y growing downward.
pub fn project(lon: f32, lat: f32) -> (f32, f32) {
    let lat = (lat as f64).clamp(-89.0, 89.0).to_radians();
    let x = (lon as f64).to_radians();
    let y = 1.25 * (std::f64::consts::FRAC_PI_4 + 0.4 * lat).tan().ln();
    (x as f32, -y as f32)
}

struct Shape {
    country: usize,
    rings: Vec<Vec<(f32, f32)>>,
    /// min x, min y, max x, max y in map units.
    bbox: [f32; 4],
}

pub struct MapData {
    shapes: Vec<Shape>,
    labels: Vec<(f32, f32)>,
    /// Land area of each country in square map units.
    areas: Vec<f32>,
    /// World bounds in map units: left, top, right, bottom.
    bounds: [f32; 4],
}

impl MapData {
    pub fn new(countries: &[Country]) -> Self {
        let mut shapes = Vec::new();
        let mut labels = Vec::new();
        let mut areas = Vec::new();
        for (index, country) in countries.iter().enumerate() {
            labels.push(project(country.label.0, country.label.1));
            let mut area = 0.0f32;
            for polygon in &country.polygons {
                let rings: Vec<Vec<(f32, f32)>> = polygon
                    .iter()
                    .map(|ring| ring.iter().map(|&(lon, lat)| project(lon, lat)).collect())
                    .collect();
                let mut bbox = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                for &(x, y) in rings.iter().flatten() {
                    bbox[0] = bbox[0].min(x);
                    bbox[1] = bbox[1].min(y);
                    bbox[2] = bbox[2].max(x);
                    bbox[3] = bbox[3].max(y);
                }
                if let Some(outer) = rings.first() {
                    area += ring_area(outer);
                }
                shapes.push(Shape {
                    country: index,
                    rings,
                    bbox,
                });
            }
            areas.push(area);
        }
        let pi = std::f32::consts::PI;
        let bounds = [
            -pi,
            project(0.0, LAT_TOP as f32).1,
            pi,
            project(0.0, LAT_BOTTOM as f32).1,
        ];
        MapData {
            shapes,
            labels,
            areas,
            bounds,
        }
    }

    fn world_size(&self) -> (f32, f32) {
        (
            self.bounds[2] - self.bounds[0],
            self.bounds[3] - self.bounds[1],
        )
    }

    /// Pixels per map unit when the whole world fits a `w` x `h` image.
    fn base_scale(&self, w: usize, h: usize) -> f32 {
        let (world_w, world_h) = self.world_size();
        (w as f32 / world_w).min(h as f32 / world_h)
    }
}

fn ring_area(ring: &[(f32, f32)]) -> f32 {
    let mut sum = 0.0f32;
    for i in 0..ring.len() {
        let (x0, y0) = ring[i];
        let (x1, y1) = ring[(i + 1) % ring.len()];
        sum += x0 * y1 - x1 * y0;
    }
    sum.abs() / 2.0
}

/// A named lon/lat box the camera can jump to.
pub struct Region {
    pub name: &'static str,
    pub west: f32,
    pub south: f32,
    pub east: f32,
    pub north: f32,
}

/// Regions bound to the number keys 1-9, in order.
pub const REGIONS: [Region; 9] = [
    Region { name: "World", west: -180.0, south: -58.0, east: 180.0, north: 84.0 },
    Region { name: "Europe", west: -25.0, south: 34.0, east: 45.0, north: 72.0 },
    Region { name: "Africa", west: -27.0, south: -36.0, east: 60.0, north: 38.0 },
    Region { name: "Asia", west: 25.0, south: -12.0, east: 150.0, north: 56.0 },
    Region { name: "North America", west: -170.0, south: 5.0, east: -50.0, north: 75.0 },
    Region { name: "South America", west: -85.0, south: -57.0, east: -32.0, north: 14.0 },
    // Crosses the date line (east of 180) to take in Samoa, Tonga and Kiribati.
    Region { name: "Oceania", west: 110.0, south: -50.0, east: 215.0, north: 18.0 },
    Region { name: "Caribbean", west: -93.0, south: 6.0, east: -58.0, north: 28.0 },
    Region { name: "Middle East", west: 24.0, south: 11.0, east: 64.0, north: 43.0 },
];

/// Index in `REGIONS` of the camera region called `name`.
pub fn region_index(name: &str) -> Option<usize> {
    REGIONS.iter().position(|region| region.name == name)
}

/// Camera: centre in map units plus a zoom factor (1 = whole world fits).
#[derive(Clone, Copy)]
pub struct Viewport {
    pub cx: f32,
    pub cy: f32,
    pub zoom: f32,
}

impl Viewport {
    pub fn world(map: &MapData) -> Self {
        Viewport {
            cx: (map.bounds[0] + map.bounds[2]) / 2.0,
            cy: (map.bounds[1] + map.bounds[3]) / 2.0,
            zoom: MIN_ZOOM,
        }
    }

    /// Camera that fits `region` inside a `w` x `h` pixel image.
    pub fn fit(map: &MapData, region: &Region, w: usize, h: usize) -> Self {
        if w == 0 || h == 0 {
            return Viewport::world(map);
        }
        let (x0, y0) = project(region.west, region.north);
        let (x1, y1) = project(region.east, region.south);
        let base = map.base_scale(w, h);
        let zoom = (w as f32 / ((x1 - x0) * base)).min(h as f32 / ((y1 - y0) * base));
        let mut view = Viewport {
            cx: (x0 + x1) / 2.0,
            cy: (y0 + y1) / 2.0,
            zoom: zoom.clamp(MIN_ZOOM, MAX_ZOOM),
        };
        view.clamp(map, w, h);
        view
    }

    pub fn zoom_by(&mut self, factor: f32, map: &MapData, w: usize, h: usize) {
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        self.clamp(map, w, h);
    }

    /// Pan by a fraction of the visible area (dx, dy in -1..1).
    pub fn pan(&mut self, dx: f32, dy: f32, map: &MapData, w: usize, h: usize) {
        let scale = map.base_scale(w, h) * self.zoom;
        self.cx += dx * w as f32 / scale;
        self.cy += dy * h as f32 / scale;
        self.clamp(map, w, h);
    }

    /// Keep the view inside the world vertically and wrap it around the date
    /// line horizontally; centre it on any axis where the world is smaller
    /// than the view.
    pub fn clamp(&mut self, map: &MapData, w: usize, h: usize) {
        if w == 0 || h == 0 {
            return; // No room for a map (tiny window); nothing to clamp against.
        }
        let scale = map.base_scale(w, h) * self.zoom;
        let half_w = w as f32 / scale / 2.0;
        let half_h = h as f32 / scale / 2.0;
        let [left, top, right, bottom] = map.bounds;
        self.cx = if half_w * 2.0 >= right - left {
            (left + right) / 2.0
        } else {
            left + (self.cx - left).rem_euclid(right - left)
        };
        self.cy = if half_h * 2.0 >= bottom - top {
            (top + bottom) / 2.0
        } else {
            self.cy.clamp(top + half_h, bottom - half_h)
        };
    }
}

pub struct RenderOptions {
    /// Border half-thickness: false = 1px lines, true = 2px lines.
    pub thick_borders: bool,
    /// Radius in pixels of the marker drawn for countries too small to see.
    pub marker_radius: f32,
}

/// Which country is drawn at each pixel of a rendered map, for mouse hover.
pub struct HitMap {
    /// 0 = ocean, n = country n-1.
    ids: Vec<u8>,
    w: usize,
    h: usize,
    /// Centre x, centre y and country of each marker drawn.
    markers: Vec<(f32, f32, usize)>,
    marker_radius: f32,
}

impl HitMap {
    /// Country under pixel (`x`, `y`), if any. Markers win over land.
    pub fn country_at(&self, x: usize, y: usize) -> Option<usize> {
        if x >= self.w || y >= self.h {
            return None;
        }
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let reach = (self.marker_radius + 1.0) * (self.marker_radius + 1.0);
        let nearest = self
            .markers
            .iter()
            .map(|&(mx, my, country)| ((mx - px) * (mx - px) + (my - py) * (my - py), country))
            .filter(|&(distance, _)| distance <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, country)) = nearest {
            return Some(country);
        }
        match self.ids[y * self.w + x] {
            0 => None,
            id => Some(id as usize - 1),
        }
    }
}

pub struct Rendered {
    /// `w` x `h` RGB pixels.
    pub rgb: Vec<u8>,
    pub hits: HitMap,
}

/// Render the map to a `w` x `h` RGB image. `colors[i]` is the fill colour of
/// country `i`.
pub fn render(
    map: &MapData,
    view: &Viewport,
    w: usize,
    h: usize,
    colors: &[[u8; 3]],
    options: &RenderOptions,
) -> Rendered {
    assert!(w > 0 && h > 0, "map image must not be empty");
    let scale = map.base_scale(w, h) * view.zoom;
    let off_x = w as f32 / 2.0 - view.cx * scale;
    let off_y = h as f32 / 2.0 - view.cy * scale;

    // The map wraps around the date line: when the view is narrower than the
    // world, also draw copies one world-width to each side (in pixels).
    let world_px = map.world_size().0 * scale;
    let wraps: &[f32] = if (w as f32) < world_px {
        &[-world_px, 0.0, world_px]
    } else {
        &[0.0]
    };

    // Pass 1: fill an id buffer. 0 = ocean, n = country n-1.
    let mut ids = vec![0u8; w * h];
    let mut rows: Vec<Vec<f32>> = vec![Vec::new(); h];
    for shape in &map.shapes {
        let min_y = shape.bbox[1] * scale + off_y;
        let max_y = shape.bbox[3] * scale + off_y;
        if max_y < 0.0 || min_y > h as f32 {
            continue;
        }
        for &wrap in wraps {
            let off_x = off_x + wrap;
            let min_x = shape.bbox[0] * scale + off_x;
            let max_x = shape.bbox[2] * scale + off_x;
            if max_x < 0.0 || min_x > w as f32 {
                continue;
            }
            fill_shape(
                &mut ids,
                w,
                h,
                shape,
                scale,
                off_x,
                off_y,
                (shape.country + 1) as u8,
                &mut rows,
            );
        }
    }

    // Pass 2: colour, drawing a border wherever neighbouring ids differ.
    let mut palette = [OCEAN; 256];
    for (i, color) in colors.iter().enumerate() {
        palette[i + 1] = *color;
    }
    let mut rgb = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let id = ids[i];
            let mut border = (x + 1 < w && ids[i + 1] != id) || (y + 1 < h && ids[i + w] != id);
            if options.thick_borders && !border {
                border = (x > 0 && ids[i - 1] != id) || (y > 0 && ids[i - w] != id);
            }
            let color = if border { BORDER } else { palette[id as usize] };
            rgb[i * 3..i * 3 + 3].copy_from_slice(&color);
        }
    }

    // Pass 3: markers for countries too small to see at this zoom.
    let mut markers = Vec::new();
    let r = options.marker_radius;
    let marker_area = std::f32::consts::PI * r * r;
    for (i, &(lx, ly)) in map.labels.iter().enumerate() {
        // Countries outside the quiz get no marker; it would only add clutter.
        if colors[i] == INACTIVE || map.areas[i] * scale * scale >= marker_area * 2.0 {
            continue;
        }
        let cy = ly * scale + off_y;
        let color = if colors[i] == HIDDEN { HIDDEN_MARKER } else { colors[i] };
        for &wrap in wraps {
            let cx = lx * scale + off_x + wrap;
            if draw_marker(&mut rgb, w, h, cx, cy, r, color) {
                markers.push((cx, cy, i));
            }
        }
    }
    Rendered {
        rgb,
        hits: HitMap {
            ids,
            w,
            h,
            markers,
            marker_radius: r,
        },
    }
}

/// Even-odd scanline fill of one polygon (with holes) into the id buffer.
#[allow(clippy::too_many_arguments)]
fn fill_shape(
    ids: &mut [u8],
    w: usize,
    h: usize,
    shape: &Shape,
    scale: f32,
    off_x: f32,
    off_y: f32,
    id: u8,
    rows: &mut [Vec<f32>],
) {
    let mut first_row = usize::MAX;
    let mut last_row = 0usize;
    for ring in &shape.rings {
        for i in 0..ring.len() {
            let (ax, ay) = ring[i];
            let (bx, by) = ring[(i + 1) % ring.len()];
            let (ax, ay) = (ax * scale + off_x, ay * scale + off_y);
            let (bx, by) = (bx * scale + off_x, by * scale + off_y);
            if ay == by {
                continue;
            }
            let (top, bottom) = if ay < by { (ay, by) } else { (by, ay) };
            // Scanline centres (row + 0.5) covered by this edge: top <= c < bottom.
            let start = (top - 0.5).ceil().max(0.0) as usize;
            let end = ((bottom - 0.5).ceil().max(0.0) as usize).min(h);
            if start >= end {
                continue;
            }
            let slope = (bx - ax) / (by - ay);
            for (row, crossings) in rows.iter_mut().enumerate().take(end).skip(start) {
                let centre = row as f32 + 0.5;
                crossings.push(ax + (centre - ay) * slope);
            }
            first_row = first_row.min(start);
            last_row = last_row.max(end);
        }
    }
    if first_row == usize::MAX {
        return;
    }
    for (row, crossings) in rows.iter_mut().enumerate().take(last_row).skip(first_row) {
        crossings.sort_by(|a, b| a.total_cmp(b));
        for pair in crossings.chunks_exact(2) {
            let start = (pair[0] - 0.5).ceil().max(0.0) as usize;
            let end = ((pair[1] - 0.5).ceil().max(0.0) as usize).min(w);
            if start < end {
                ids[row * w + start..row * w + end].fill(id);
            }
        }
        crossings.clear();
    }
}

/// Draw a marker circle. Returns false if it lies wholly outside the image.
fn draw_marker(
    rgb: &mut [u8],
    w: usize,
    h: usize,
    cx: f32,
    cy: f32,
    r: f32,
    color: [u8; 3],
) -> bool {
    if cx < -r || cy < -r || cx > w as f32 + r || cy > h as f32 + r {
        return false;
    }
    let outline = (r * 0.3).max(1.0);
    let inner = (r - outline) * (r - outline);
    let x0 = (cx - r).floor().max(0.0) as usize;
    let x1 = ((cx + r).ceil().max(0.0) as usize).min(w.saturating_sub(1));
    let y0 = (cy - r).floor().max(0.0) as usize;
    let y1 = ((cy + r).ceil().max(0.0) as usize).min(h.saturating_sub(1));
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = x as f32 + 0.5 - cx;
            let dy = y as f32 + 0.5 - cy;
            let d2 = dx * dx + dy * dy;
            if d2 > r * r {
                continue;
            }
            let c = if d2 > inner { BORDER } else { color };
            let i = (y * w + x) * 3;
            rgb[i..i + 3].copy_from_slice(&c);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data;

    /// Pixel of a lon/lat point in a whole-world render.
    fn pixel(map: &MapData, view: &Viewport, w: usize, h: usize, lon: f32, lat: f32) -> (usize, usize) {
        let scale = map.base_scale(w, h) * view.zoom;
        let (x, y) = project(lon, lat);
        (
            ((x - view.cx) * scale + w as f32 / 2.0) as usize,
            ((y - view.cy) * scale + h as f32 / 2.0) as usize,
        )
    }

    #[test]
    fn hit_map_finds_countries_and_markers() {
        let countries = data::load();
        let map = MapData::new(&countries);
        let (w, h) = (1800, 900);
        let view = Viewport::world(&map);
        let colors = vec![HIDDEN; countries.len()];
        let options = RenderOptions {
            thick_borders: false,
            marker_radius: 5.0,
        };
        let rendered = render(&map, &view, w, h, &colors, &options);
        let code_at = |lon: f32, lat: f32| {
            let (x, y) = pixel(&map, &view, w, h, lon, lat);
            rendered.hits.country_at(x, y).map(|i| countries[i].code.as_str())
        };
        assert_eq!(code_at(2.5, 46.5), Some("FRA"));
        assert_eq!(code_at(-100.0, 40.0), Some("USA"));
        assert_eq!(code_at(-40.0, 73.0), Some("DNK")); // Greenland fills with its owner
        assert_eq!(code_at(-30.0, 30.0), None); // mid-Atlantic
        // Tuvalu is far too small to fill a pixel; its marker must answer.
        let tuvalu = countries.iter().find(|c| c.code == "TUV").unwrap();
        assert_eq!(code_at(tuvalu.label.0, tuvalu.label.1), Some("TUV"));
        assert_eq!(rendered.hits.country_at(w, h), None); // outside the image
    }
}
