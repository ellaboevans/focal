//! Surface textures drawn over the blur: grain, frost and mist (fogged glass
//! with condensation droplets). Each is generated here as a square tile that
//! repeats seamlessly, in premultiplied RGBA, so every platform draws the
//! same thing. Generation is deterministic (fixed seeds) and takes a few
//! milliseconds; the strength setting is the layer's opacity, so the tile
//! never needs redrawing when it changes.

use crate::settings::Texture;

/// Tile size in pixels. Larger tiles hide the repeat; grain has no
/// structure to repeat, so a small tile does.
pub fn tile_size(t: Texture) -> usize {
    match t {
        Texture::None => 0,
        Texture::Grain => 256,
        Texture::Frost => 512,
        Texture::Mist => 1024,
    }
}

/// The tile for `t`, `tile_size(t)` pixels square, premultiplied RGBA,
/// rows top to bottom. Empty for `Texture::None`.
pub fn render(t: Texture) -> Vec<u8> {
    let n = tile_size(t);
    let mut px = Layers::new(n);
    match t {
        Texture::None => return Vec::new(),
        Texture::Grain => grain(&mut px),
        Texture::Frost => frost(&mut px),
        Texture::Mist => mist(&mut px),
    }
    px.to_rgba()
}

/// White and black coverage per pixel; the texture lightens and darkens.
struct Layers {
    n: usize,
    white: Vec<f32>,
    black: Vec<f32>,
}

impl Layers {
    fn new(n: usize) -> Self {
        Self { n, white: vec![0.0; n * n], black: vec![0.0; n * n] }
    }

    /// Black over white, premultiplied.
    fn to_rgba(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.n * self.n * 4);
        for (w, b) in self.white.iter().zip(&self.black) {
            let (w, b) = (w.clamp(0.0, 1.0), b.clamp(0.0, 1.0));
            let alpha = b + w * (1.0 - b);
            let grey = (w * (1.0 - b) * 255.0).round() as u8;
            out.extend_from_slice(&[grey, grey, grey, (alpha * 255.0).round() as u8]);
        }
        out
    }
}

/// SplitMix64: small, fast, good enough for visual noise.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in [0, 1).
    fn unit(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Roughly normal, mean 0, in about [-1, 1].
    fn bell(&mut self) -> f32 {
        (self.unit() + self.unit() + self.unit()) / 1.5 - 1.0
    }
}

/// Tileable value noise: random values on a `cells`×`cells` lattice that
/// wraps, smoothly interpolated. `cells` must divide the tile size.
struct ValueNoise {
    cells: usize,
    lattice: Vec<f32>,
}

impl ValueNoise {
    fn new(cells: usize, rng: &mut Rng) -> Self {
        Self { cells, lattice: (0..cells * cells).map(|_| rng.unit()).collect() }
    }

    /// `u`, `v` in tile units [0, 1).
    fn at(&self, u: f32, v: f32) -> f32 {
        let c = self.cells;
        let (x, y) = (u * c as f32, v * c as f32);
        let (x0, y0) = (x.floor() as usize % c, y.floor() as usize % c);
        let (x1, y1) = ((x0 + 1) % c, (y0 + 1) % c);
        let s = |t: f32| t * t * (3.0 - 2.0 * t);
        let (fx, fy) = (s(x.fract()), s(y.fract()));
        let l = |x: usize, y: usize| self.lattice[y * c + x];
        let top = l(x0, y0) + (l(x1, y0) - l(x0, y0)) * fx;
        let bottom = l(x0, y1) + (l(x1, y1) - l(x0, y1)) * fx;
        top + (bottom - top) * fy
    }
}

/// Fractal noise in [0, 1]: `octaves` layers of value noise, each twice as
/// fine and half as strong, starting at `cells`.
fn fbm(n: usize, cells: usize, octaves: u32, rng: &mut Rng) -> Vec<f32> {
    let layers: Vec<ValueNoise> = (0..octaves).map(|o| ValueNoise::new(cells << o, rng)).collect();
    let total: f32 = (0..octaves).map(|o| 0.5f32.powi(o as i32)).sum();
    let mut out = vec![0.0; n * n];
    for y in 0..n {
        for x in 0..n {
            let (u, v) = (x as f32 / n as f32, y as f32 / n as f32);
            let sum: f32 = layers.iter().enumerate().map(|(o, l)| l.at(u, v) * 0.5f32.powi(o as i32)).sum();
            out[y * n + x] = sum / total;
        }
    }
    out
}

fn grain(px: &mut Layers) {
    let mut rng = Rng(0x67_7261_696e);
    for i in 0..px.n * px.n {
        let v = rng.bell();
        if v > 0.0 {
            px.white[i] = 0.45 * v;
        } else {
            px.black[i] = 0.45 * -v;
        }
    }
}

fn frost(px: &mut Layers) {
    let n = px.n;
    let mut rng = Rng(0x66_726f_7374);
    // A soft, uneven haze, as on frosted glass.
    let haze = fbm(n, 4, 5, &mut rng);
    for ((white, black), h) in px.white.iter_mut().zip(px.black.iter_mut()).zip(&haze) {
        *white = 0.10 + 0.30 * h * h;
        // Fine crystalline sparkle: rare bright and dark specks.
        let v = rng.bell();
        if v > 0.55 {
            *white += (v - 0.55) * 1.4;
        } else if v < -0.6 {
            *black = (-v - 0.6) * 0.9;
        }
    }
}

fn mist(px: &mut Layers) {
    let n = px.n;
    let mut rng = Rng(0x6d69_7374);
    // Fog: thick in patches, thinner where it has been wiped or dried.
    let fog = fbm(n, 3, 5, &mut rng);
    for (white, f) in px.white.iter_mut().zip(&fog) {
        *white = 0.22 + 0.38 * f;
    }
    // Condensation: many tiny droplets, a few large ones. A droplet is a
    // small lens lit from above: a thin dark outline (strongest on top), a
    // bright crescent low inside where light comes through, and a small
    // sharp highlight up and to the left. Inside, the fog is thinner.
    let count = n * n / 1400;
    for _ in 0..count {
        let cx = rng.unit() * n as f32;
        let cy = rng.unit() * n as f32;
        let r = 2.0 + 13.0 * rng.unit().powi(4);
        let squash = 0.85 + 0.3 * rng.unit();
        let reach = (r * 1.2).ceil() as i64 + 1;
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let (fx, fy) = (dx as f32 / r, dy as f32 / (r * squash));
                let d = (fx * fx + fy * fy).sqrt();
                if d > 1.0 + 1.0 / r {
                    continue;
                }
                // Anti-aliased edge.
                let cover = ((1.0 - d) * r + 0.5).clamp(0.0, 1.0);
                let x = (cx as i64 + dx).rem_euclid(n as i64) as usize;
                let y = (cy as i64 + dy).rem_euclid(n as i64) as usize;
                let i = y * n + x;
                let ring = |at: f32, width: f32| (1.0 - ((d - at) / width).abs()).max(0.0);
                let up = (-fy).max(0.0);
                let down = fy.max(0.0);
                // Rows grow downwards: negative fy is the top.
                let outline = ring(0.92, 0.12) * (0.35 + 0.65 * up);
                let crescent = ring(0.68, 0.25) * down * down;
                let (hx, hy) = (fx + 0.35, fy + 0.4);
                let spec = (1.0 - (hx * hx + hy * hy).sqrt() / 0.2).max(0.0);
                let white = px.white[i] * 0.55 + 0.55 * crescent + 0.95 * spec.sqrt() * (r / 6.0).min(1.0);
                let black = 0.45 * outline * (1.0 - spec);
                px.white[i] += (white - px.white[i]) * cover;
                px.black[i] += (black - px.black[i]) * cover;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_premultiplied() {
        assert!(render(Texture::None).is_empty());
        for t in [Texture::Grain, Texture::Frost, Texture::Mist] {
            let px = render(t);
            let n = tile_size(t);
            assert_eq!(px.len(), n * n * 4, "{t:?}");
            assert!(px.chunks(4).all(|p| p[0] <= p[3] && p[0] == p[1] && p[1] == p[2]), "{t:?} premultiplied grey");
            let alpha: f64 = px.chunks(4).map(|p| p[3] as f64).sum::<f64>() / (n * n) as f64 / 255.0;
            assert!((0.05..0.6).contains(&alpha), "{t:?}: mean alpha {alpha}");
        }
    }

    /// Writes each tile as raw RGBA to $FOCAL_TEXTURE_DUMP/<name>.rgba,
    /// for previewing by eye. `cargo test -p focal-core dump -- --ignored`
    #[test]
    #[ignore]
    fn dump() {
        let dir = std::env::var("FOCAL_TEXTURE_DUMP").expect("FOCAL_TEXTURE_DUMP");
        for (t, name) in [(Texture::Grain, "grain"), (Texture::Frost, "frost"), (Texture::Mist, "mist")] {
            std::fs::write(format!("{dir}/{name}.rgba"), render(t)).unwrap();
        }
    }

    #[test]
    fn deterministic() {
        assert_eq!(render(Texture::Frost), render(Texture::Frost));
    }

    #[test]
    fn noise_tiles_seamlessly() {
        let mut rng = Rng(1);
        let noise = ValueNoise::new(8, &mut rng);
        for i in 0..20 {
            let v = i as f32 / 20.0;
            assert!((noise.at(0.0, v) - noise.at(0.999_999, v)).abs() < 1e-3);
            assert!((noise.at(v, 0.0) - noise.at(v, 0.999_999)).abs() < 1e-3);
        }
    }
}
