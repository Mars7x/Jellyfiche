//! A picture of a 3D model: STL, OBJ and 3MF, lit from over the shoulder.
use crate::xml::{Bit, Parts, given};
use std::{
    fs::File,
    io::{self, Read},
    ops::ControlFlow,
    path::Path,
};

type Point = [f32; 3];
/// The most triangles, and bytes of a file, that are read.
const TRIANGLES: usize = 4_000_000;
const MOST: u64 = 256 << 20;
/// The picture's width and height, drawn twice as large and brought down.
const SIDE: usize = 1400;
const TIMES: usize = 2;

/// Whether [`draw`] draws a file of this type.
pub fn draws(key: &str) -> bool {
    matches!(key, "STL" | "OBJ" | "3MF")
}
/// The model, grey on nothing.
pub fn draw(path: &Path) -> io::Result<image::RgbaImage> {
    let key = crate::file_types::type_key(path.file_name().unwrap_or_default());
    let mut triangles = match &*key {
        "3MF" => from_3mf(path)?,
        _ => {
            let mut bytes = vec![];
            File::open(path)?.take(MOST + 1).read_to_end(&mut bytes)?;
            if bytes.len() as u64 > MOST {
                return Err(io::Error::other("The model is too large"));
            }
            match &*key {
                "OBJ" => obj(&bytes),
                _ => stl(&bytes),
            }
        }
    };
    triangles.retain(|corners| corners.iter().flatten().all(|at| at.is_finite()));
    if triangles.is_empty() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // What's modelled for games stands on y, and what's to be made on z.
    Ok(drawn(&triangles, key == "OBJ", SIDE))
}

fn stl(bytes: &[u8]) -> Vec<[Point; 3]> {
    let count = bytes.get(80..84).and_then(|count| count.try_into().ok());
    let count = count.map_or(0, u32::from_le_bytes) as usize;
    // One in words may start as any other: its length tells.
    if count > 0 && bytes.len() >= count.saturating_mul(50).saturating_add(84) {
        let facets = bytes[84..]
            .as_chunks::<50>()
            .0
            .iter()
            .take(count.min(TRIANGLES));
        let number = |facet: &[u8], at: usize| {
            let at = 12 + at * 4;
            f32::from_le_bytes([facet[at], facet[at + 1], facet[at + 2], facet[at + 3]])
        };
        return facets
            .map(|facet| {
                [0, 1, 2].map(|corner| [0, 1, 2].map(|way| number(facet, corner * 3 + way)))
            })
            .collect();
    }
    let words = String::from_utf8_lossy(bytes);
    let corners = words
        .lines()
        .filter_map(|line| point(line.trim().strip_prefix("vertex")?));
    let corners: Vec<Point> = corners.take(TRIANGLES * 3).collect();
    corners.as_chunks::<3>().0.to_vec()
}
fn point(words: &str) -> Option<Point> {
    let mut numbers = words.split_whitespace().map(|number| number.parse().ok());
    Some([numbers.next()??, numbers.next()??, numbers.next()??])
}
fn obj(bytes: &[u8]) -> Vec<[Point; 3]> {
    let words = String::from_utf8_lossy(bytes);
    let (mut points, mut triangles) = (Vec::<Point>::new(), vec![]);
    for line in words.lines() {
        if let Some(at) = line.strip_prefix("v ").and_then(point) {
            points.push(at);
        } else if let Some(face) = line.strip_prefix("f ") {
            // Told by its number, from the start or, below none, from the end.
            let corners = face.split_whitespace().filter_map(|corner| {
                let number: i64 = corner.split('/').next()?.parse().ok()?;
                let at = if number < 0 {
                    points.len() as i64 + number
                } else {
                    number - 1
                };
                points.get(usize::try_from(at).ok()?).copied()
            });
            let corners: Vec<Point> = corners.collect();
            for at in 2..corners.len() {
                if triangles.len() == TRIANGLES {
                    return triangles;
                }
                triangles.push([corners[0], corners[at - 1], corners[at]]);
            }
        }
    }
    triangles
}
fn from_3mf(path: &Path) -> io::Result<Vec<[Point; 3]>> {
    let mut parts = Parts::open(path)?;
    let models = parts.names().filter(|name| name.ends_with(".model"));
    let models: Vec<String> = models.map(str::to_owned).collect();
    let mut triangles = vec![];
    for model in models {
        let mut points = Vec::<Point>::new();
        parts.walk(&model, |bit| {
            match bit {
                Bit::Open("mesh", _) => points.clear(),
                Bit::Open("vertex", all) => {
                    let of = |name| given(all, name).and_then(|at| at.parse().ok());
                    points.push(["x", "y", "z"].map(|name| of(name).unwrap_or(0.)));
                }
                Bit::Open("triangle", all) => {
                    let of = |name| {
                        let at = given(all, name)?.parse::<usize>().ok()?;
                        points.get(at).copied()
                    };
                    if let (Some(a), Some(b), Some(c)) = (of("v1"), of("v2"), of("v3")) {
                        triangles.push([a, b, c]);
                    }
                }
                _ => {}
            }
            match triangles.len() < TRIANGLES && points.len() < TRIANGLES * 3 {
                true => ControlFlow::Continue(()),
                false => ControlFlow::Break(()),
            }
        })?;
    }
    Ok(triangles)
}

fn drawn(triangles: &[[Point; 3]], stands_on_y: bool, side: usize) -> image::RgbaImage {
    // From the front, a little to the right and above: x across, y up, and z
    // towards whoever looks.
    let (turn, tilt) = (
        (-35f32).to_radians().sin_cos(),
        25f32.to_radians().sin_cos(),
    );
    let seen = |[x, y, z]: Point| {
        let [x, y, z] = if stands_on_y { [x, y, z] } else { [x, z, -y] };
        let (x, z) = (x * turn.1 + z * turn.0, z * turn.1 - x * turn.0);
        [x, y * tilt.1 - z * tilt.0, z * tilt.1 + y * tilt.0]
    };
    let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
    for corner in triangles.iter().flatten() {
        let at = seen(*corner);
        for way in 0..2 {
            (low[way], high[way]) = (low[way].min(at[way]), high[way].max(at[way]));
        }
    }
    let wide = side * TIMES;
    let across = (high[0] - low[0])
        .max(high[1] - low[1])
        .max(f32::MIN_POSITIVE);
    let scale = wide as f32 * 0.84 / across;
    let middle = [(low[0] + high[0]) / 2., (low[1] + high[1]) / 2.];
    let placed = |corner: Point| {
        let [x, y, z] = seen(corner);
        let half = wide as f32 / 2.;
        [
            half + (x - middle[0]) * scale,
            half - (y - middle[1]) * scale,
            z * scale,
        ]
    };
    let mut nearest = vec![f32::MIN; wide * wide];
    let mut light = vec![0u8; wide * wide];
    for corners in triangles {
        let [a, b, c] = corners.map(placed);
        let (u, v) = (
            [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
            [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
        );
        // Which way it faces: whichever side of it is towards whoever looks.
        let faces = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let long = faces.iter().map(|way| way * way).sum::<f32>().sqrt();
        if long <= 0. || faces[2] == 0. || !long.is_finite() {
            continue;
        }
        let faces = faces.map(|way| way / long * faces[2].signum());
        let lit = (faces[0] * -0.36 + faces[1] * -0.62 + faces[2] * 0.70).max(0.);
        let shade = (52. + 188. * lit).min(240.) as u8;
        let within = |way: usize| {
            let [low, high] = [f32::min, f32::max].map(|of| of(of(a[way], b[way]), c[way]));
            low.floor().max(0.) as usize..(high.ceil().max(0.) as usize + 1).min(wide)
        };
        let whole = u[0] * v[1] - u[1] * v[0];
        for y in within(1) {
            for x in within(0) {
                let at = [x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]];
                let to_b = (at[0] * v[1] - at[1] * v[0]) / whole;
                let to_c = (u[0] * at[1] - u[1] * at[0]) / whole;
                if to_b < 0. || to_c < 0. || to_b + to_c > 1. {
                    continue;
                }
                let depth = a[2] + to_b * u[2] + to_c * v[2];
                let place = y * wide + x;
                if depth > nearest[place] {
                    (nearest[place], light[place]) = (depth, shade);
                }
            }
        }
    }
    image::RgbaImage::from_fn(side as u32, side as u32, |x, y| {
        let (x, y) = (x as usize * TIMES, y as usize * TIMES);
        let mut sum = (0, 0);
        for place in
            (0..TIMES).flat_map(|down| (0..TIMES).map(move |on| (y + down) * wide + x + on))
        {
            if nearest[place] > f32::MIN {
                sum = (sum.0 + u32::from(light[place]), sum.1 + 1);
            }
        }
        let shade = sum.0.checked_div(sum.1).unwrap_or(0) as u8;
        image::Rgba([
            shade,
            shade,
            shade,
            (sum.1 * 255 / (TIMES * TIMES) as u32) as u8,
        ])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUBE: &str = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nv 1 0 1\nv 1 1 1\nv 0 1 1\n\
        f 1 2 3 4\nf 5/1 6/2 7/3 8/4\nf 1 2 6 5\nf -5 -6 -2 -1\nf 1 4 8 5\nf 2 3 7 6\n";

    #[test]
    fn a_cube_shows_three_sides_each_lit_its_own_way() {
        let triangles = obj(CUBE.as_bytes());
        assert_eq!(triangles.len(), 12);
        let picture = drawn(&triangles, true, 100);
        let mut shades: Vec<u8> = picture
            .pixels()
            .filter(|p| p[3] == 255)
            .map(|p| p[0])
            .collect();
        assert!((2500..8000).contains(&shades.len()), "{}", shades.len());
        shades.sort();
        let main = shades
            .chunk_by(|a, b| a == b)
            .filter(|same| same.len() > 200);
        assert_eq!(main.count(), 3);
        assert_eq!(picture.get_pixel(0, 0)[3], 0);
    }
    #[test]
    fn both_kinds_of_stl_say_the_same() {
        let words = "solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\n vertex 0 1e0 0\nendloop\nendfacet\nendsolid a";
        let mut bytes = vec![0; 80];
        bytes.extend(1u32.to_le_bytes());
        for number in [0f32, 0., 1., 0., 0., 0., 1., 0., 0., 0., 1., 0.] {
            bytes.extend(number.to_le_bytes());
        }
        bytes.extend([0, 0]);
        assert_eq!(stl(&bytes), stl(words.as_bytes()));
        assert_eq!(stl(&bytes), [[[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]]]);
        assert!(stl(b"nothing").is_empty());
    }
}
