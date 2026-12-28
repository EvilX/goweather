//! What each kind of weather looks like.

use goweather::conditions::Condition;

/// Colours of the sky and the clouds, 0xRRGGBB.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub top: u32,
    pub bottom: u32,
    pub lit: u32,
    pub shade: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// Visibility of the sun or the moon.
    pub orb: f32,
    pub stars: f32,
    pub cover: f32,
    pub cloud_size: f32,
    /// 0 is a flat layer, 1 is heaps.
    pub cloud_body: f32,
    pub rain: f32,
    pub drop_length: f32,
    pub snow: f32,
    pub fog: f32,
    pub ice: f32,
    pub lightning: bool,
}

impl Scene {
    pub fn new(condition: Condition) -> Scene {
        use Condition::*;
        let clouds = |cover, cloud_size, cloud_body| Scene {
            cover,
            cloud_size,
            cloud_body,
            ..Scene::default()
        };
        match condition {
            Clear => Scene { orb: 1.0, stars: 1.0, ..clouds(0.0, 200.0, 0.0) },
            MostlyClear => Scene { orb: 1.0, stars: 1.0, ..clouds(0.49, 190.0, 1.0) },
            PartlyCloudy => Scene { orb: 1.0, stars: 1.0, ..clouds(0.60, 235.0, 1.0) },
            Overcast => clouds(0.74, 250.0, 0.6),
            Fog => Scene { fog: 1.0, ..clouds(0.0, 200.0, 0.0) },
            Drizzle => Scene { rain: 0.42, drop_length: 11.0, ..clouds(0.70, 270.0, 0.35) },
            Rain => Scene { rain: 0.62, drop_length: 34.0, ..clouds(0.74, 250.0, 0.6) },
            Showers => Scene {
                orb: 0.9,
                stars: 0.4,
                rain: 0.74,
                drop_length: 52.0,
                ..clouds(0.56, 240.0, 1.0)
            },
            FreezingRain => {
                Scene { rain: 0.5, drop_length: 16.0, ice: 1.0, ..clouds(0.68, 270.0, 0.4) }
            }
            Snow => Scene { snow: 1.0, ..clouds(0.60, 270.0, 0.5) },
            Thunderstorm => {
                Scene { rain: 0.5, drop_length: 44.0, lightning: true, ..clouds(0.76, 230.0, 0.85) }
            }
        }
    }

    /// Clouds drift slowly, so only what falls needs smooth motion.
    pub fn frames_per_second(&self) -> u64 {
        if self.rain > 0.0 || self.snow > 0.0 { 24 } else { 10 }
    }
}

const fn palette(top: u32, bottom: u32, lit: u32, shade: u32) -> Palette {
    Palette { top, bottom, lit, shade }
}

/// Light theme by day and night, dark theme by day and night.
type Palettes = [Palette; 4];

const FAIR: Palettes = [
    palette(0x62b2ee, 0xdcf1fb, 0xffffff, 0xa9c8e2),
    palette(0x929ed6, 0xebe2f0, 0xf1ecf8, 0x9a9fcb),
    palette(0x0b3a72, 0x1f659d, 0x43698f, 0x17426f),
    palette(0x060a22, 0x202e64, 0x3f4c7c, 0x10163a),
];
const GREY: Palettes = [
    palette(0xa3b3c2, 0xe3e9ee, 0xf3f6f8, 0x9dadbc),
    palette(0x949db8, 0xdcdde8, 0xe4e5ef, 0x8f98b4),
    palette(0x2a3846, 0x4a5a6a, 0x5f7081, 0x25313d),
    palette(0x0c121c, 0x263042, 0x39465c, 0x0e1520),
];
const RAIN: Palettes = [
    palette(0x90abc3, 0xd8e4ed, 0xe2ebf1, 0x8ca6bd),
    palette(0x8794b8, 0xd3d7e6, 0xd7dbe9, 0x858fb2),
    palette(0x1b3145, 0x3a566e, 0x4b6982, 0x182a3a),
    palette(0x091220, 0x1f2f47, 0x304260, 0x0a1322),
];
const FOG: Palettes = [
    palette(0xbfc9ce, 0xf0f2f2, 0xffffff, 0xb0bbc0),
    palette(0xa9afc4, 0xe2e3ec, 0xf0f0f6, 0x9ba2b9),
    palette(0x36424a, 0x5b686f, 0x6b787e, 0x2c373d),
    palette(0x131a26, 0x333d4d, 0x444f60, 0x101621),
];
const SNOW: Palettes = [
    palette(0xa9c9e4, 0xeef5fb, 0xfafdff, 0xa9c4dc),
    palette(0x98a7d2, 0xe2e5f3, 0xe9ecf7, 0x949fc6),
    palette(0x223d5b, 0x426180, 0x50708d, 0x223a55),
    palette(0x0c1630, 0x2b3c64, 0x40527c, 0x0f1935),
];
const STORM: Palettes = [
    palette(0x9a96c2, 0xddd6e8, 0xe3dcef, 0x9490bb),
    palette(0x908cbd, 0xd6cfe6, 0xd8d0ea, 0x8a86b5),
    palette(0x1b1536, 0x43376c, 0x58498a, 0x161030),
    palette(0x0d0920, 0x2c2350, 0x43366f, 0x0b071b),
];

pub fn colours(condition: Condition, is_day: bool, dark: bool) -> Palette {
    use Condition::*;
    let palettes = match condition {
        Clear | MostlyClear | PartlyCloudy => FAIR,
        Overcast | Drizzle => GREY,
        Rain | Showers => RAIN,
        Fog => FOG,
        Snow | FreezingRain => SNOW,
        Thunderstorm => STORM,
    };
    palettes[usize::from(dark) * 2 + usize::from(!is_day)]
}

/// Glow of the sun or the moon, streaks of rain and hills in the fog.
pub fn accents(is_day: bool, dark: bool) -> [u32; 3] {
    match (dark, is_day) {
        (false, true) => [0xffe27a, 0x4d6c8a, 0x71848c],
        (false, false) => [0xfff3d6, 0x56618c, 0x6d7596],
        (true, true) => [0xffb24a, 0xc6dcf0, 0x1b262c],
        (true, false) => [0xaebcf5, 0xc6dcf0, 0x060a12],
    }
}

/// Cosine of the phase and the lit side: 1 is the left one, -1 the right one. The
/// waxing moon is lit on the right in the north and on the left in the south.
pub fn moon(phase: f64, latitude: f64) -> (f32, f32) {
    let left = (phase > 0.5) == (latitude >= 0.0);
    ((phase * std::f64::consts::TAU).cos() as f32, if left { 1.0 } else { -1.0 })
}

/// Brightness of the lightning: a flash every nine seconds with a faint afterglow.
pub fn flash(seconds: f64) -> f32 {
    let t = (seconds % 9.0) as f32;
    let flash = if t < 1.6 { (-t * 2.6).exp() * (t * 9.0).min(1.0) } else { 0.0 };
    flash.max(0.16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moon_sides() {
        assert_eq!(moon(0.25, 52.0).1, -1.0);
        assert_eq!(moon(0.75, 52.0).1, 1.0);
        assert_eq!(moon(0.75, -34.0).1, -1.0);
        assert!((moon(0.5, 52.0).0 + 1.0).abs() < 1e-6);
        assert!((moon(0.0, 52.0).0 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn sky_leaves_the_text_readable() {
        let channel = |c: u32| {
            let c = f64::from(c & 0xff) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        let light =
            |c: u32| 0.2126 * channel(c >> 16) + 0.7152 * channel(c >> 8) + 0.0722 * channel(c);
        for condition in [0, 1, 2, 3, 45, 51, 56, 61, 71, 80, 95].map(Condition::from_wmo) {
            for is_day in [true, false] {
                let p = colours(condition, is_day, false);
                for c in [p.top, p.bottom, p.lit, p.shade] {
                    // The text is black that lets a fifth of the background through.
                    let text = [16, 8, 0].map(|shift| ((c >> shift & 0xff) / 5) << shift);
                    let text = light(text[0] | text[1] | text[2]);
                    assert!((light(c) + 0.05) / (text + 0.05) >= 4.5, "{condition:?} {c:x}");
                }
                let p = colours(condition, is_day, true);
                for c in [p.top, p.bottom, p.lit, p.shade] {
                    assert!(1.05 / (light(c) + 0.05) >= 4.5, "{condition:?} {c:x}");
                }
            }
        }
    }

    #[test]
    fn lightning_is_rare() {
        assert!(flash(0.2) > 0.5);
        assert_eq!(flash(5.0), 0.16);
        assert_eq!(flash(8.9), 0.16);
    }
}
