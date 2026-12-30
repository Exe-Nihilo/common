//! Draws a program's icon and puts it in the program, for use in a `build.rs`.
//! The linker takes the finished resource file as it is, so no other tool is
//! needed.

pub type Rgb = [f32; 3];

/// A box with round corners in a drawing of 64 by 64: left, top, right,
/// bottom, corner size at the top and at the bottom, colour at the top and at
/// the bottom.
pub type Shape = (f32, f32, f32, f32, f32, f32, Rgb, Rgb);

// The colours our icons are drawn in.
pub const DARK: Rgb = [58.0, 44.0, 100.0];
pub const BODY: Rgb = [92.0, 72.0, 152.0];
pub const FLAP: Rgb = [170.0, 146.0, 232.0];
pub const FLAP_LOW: Rgb = [136.0, 112.0, 204.0];
pub const LIGHT: Rgb = [246.0, 240.0, 255.0];

fn inside(s: &Shape, x: f32, y: f32) -> bool {
    let (l, t, r, b, up, low, ..) = *s;
    if x < l || x > r || y < t || y > b {
        return false;
    }
    let round = if y < (t + b) / 2.0 { up } else { low };
    let (dx, dy) = ((l + round - x).max(x - (r - round)), (t + round - y).max(y - (b - round)));
    dx <= 0.0 || dy <= 0.0 || dx * dx + dy * dy <= round * round
}

/// Pixels as blue, green, red, alpha; from the top.
fn draw(shapes: &[Shape], size: usize) -> Vec<[u8; 4]> {
    const N: usize = 8;
    let mut px = vec![];
    for i in 0..size * size {
        let (mut sum, mut hits) = ([0.0; 3], 0.0);
        for k in 0..N * N {
            let at = |p: usize, sub: usize| (p as f32 + (sub as f32 + 0.5) / N as f32) * 64.0 / size as f32;
            let (x, y) = (at(i % size, k % N), at(i / size, k / N));
            // The holes would only be specks in a small picture.
            if let Some(s) = shapes.iter().rev().find(|s| inside(s, x, y) && (size > 64 || s.2 - s.0 > 4.0)) {
                let down = (y - s.1) / (s.3 - s.1);
                for c in 0..3 {
                    sum[c] += s.6[c] + (s.7[c] - s.6[c]) * down;
                }
                hits += 1.0;
            }
        }
        let c = |n: usize| if hits > 0.0 { (sum[n] / hits) as u8 } else { 0 };
        px.push([c(2), c(1), c(0), (hits * 255.0 / (N * N) as f32) as u8]);
    }
    px
}

/// One picture the way icons store it: upside down, with an empty mask below.
fn picture(shapes: &[Shape], size: usize) -> Vec<u8> {
    let mut v = vec![];
    for n in [40, size as u32, size as u32 * 2, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
        v.extend(n.to_le_bytes());
    }
    let px = draw(shapes, size);
    px.chunks(size).rev().for_each(|row| v.extend(row.concat()));
    v.resize(v.len() + size.div_ceil(32) * 4 * size, 0);
    v
}

fn resource(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for n in [0xFFFF, kind, 0xFFFF, id, 0, 0, 0x1030, 0, 0, 0, 0, 0] {
        out.extend(n.to_le_bytes());
    }
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
}

/// Gives the program `name` this icon.
pub fn icon(name: &str, shapes: &[Shape]) {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    const SIZES: [usize; 8] = [16, 20, 24, 32, 40, 48, 64, 256];
    let mut res = vec![];
    // The file starts with an empty entry.
    resource(&mut res, 0, 0, &[]);
    let mut group: Vec<u8> = [0u16, 1, SIZES.len() as u16].iter().flat_map(|n| n.to_le_bytes()).collect();
    for (i, size) in SIZES.into_iter().enumerate() {
        let p = picture(shapes, size);
        resource(&mut res, 3, i as u16 + 1, &p);
        // 256 is written as 0.
        group.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((p.len() as u32).to_le_bytes());
        group.extend((i as u16 + 1).to_le_bytes());
    }
    resource(&mut res, 14, 1, &group);
    let file = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join(format!("{name}.res"));
    std::fs::write(&file, res).unwrap();
    println!("cargo:rustc-link-arg-bin={name}={}", file.display());
}
