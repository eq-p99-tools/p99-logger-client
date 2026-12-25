//! The desktop PCs a new profile can describe.
//!
//! Each processor and graphics card were sold for the same kind of PC in the
//! same years and are spelled the way Windows reports them. How often a PC is
//! chosen follows its card's share in Steam's hardware survey of November
//! 2026, in hundredths of a percent; PCs with the same card divide its share.
//! The display sizes roughly follow the same survey. It says nothing about
//! refresh rates or the size of a game's window, so those numbers are guesses.

use crate::pick::weighted;
use rand::Rng;

pub struct Pc {
    pub cpu: &'static str,
    pub graphics_card: &'static str,
    displays: &'static [(Display, u32)],
}

#[derive(Clone, Copy)]
pub struct Display {
    pub size: [u32; 2],
    pub hz: u32,
}

const fn pc(
    cpu: &'static str,
    graphics_card: &'static str,
    displays: &'static [(Display, u32)],
) -> Pc {
    Pc {
        cpu,
        graphics_card,
        displays,
    }
}

const fn display(width: u32, height: u32, hz: u32) -> Display {
    Display {
        size: [width, height],
        hz,
    }
}

/// Displays bought with older or cheaper cards. A rate of 59 is how Direct3D 9
/// gives the 59.94 Hz of many displays.
const MODEST: &[(Display, u32)] = &[
    (display(1920, 1080, 60), 52),
    (display(1920, 1080, 59), 6),
    (display(1920, 1080, 75), 7),
    (display(1920, 1080, 144), 9),
    (display(1280, 1024, 60), 2),
    (display(1280, 1024, 75), 1),
    (display(1680, 1050, 59), 2),
    (display(1680, 1050, 60), 1),
    (display(1920, 1200, 59), 2),
    (display(1920, 1200, 60), 2),
    (display(2560, 1080, 60), 1),
    (display(2560, 1440, 59), 3),
    (display(2560, 1440, 60), 6),
    (display(2560, 1440, 144), 4),
    (display(3840, 2160, 60), 2),
];

const USUAL: &[(Display, u32)] = &[
    (display(1920, 1080, 60), 26),
    (display(1920, 1080, 59), 3),
    (display(1920, 1080, 75), 6),
    (display(1920, 1080, 144), 15),
    (display(1920, 1080, 165), 8),
    (display(1920, 1200, 59), 1),
    (display(1920, 1200, 60), 2),
    (display(2560, 1080, 75), 1),
    (display(2560, 1440, 59), 3),
    (display(2560, 1440, 60), 7),
    (display(2560, 1440, 144), 11),
    (display(2560, 1440, 165), 7),
    (display(3440, 1440, 60), 1),
    (display(3440, 1440, 100), 2),
    (display(3840, 2160, 60), 5),
];

const FAST: &[(Display, u32)] = &[
    (display(1920, 1080, 60), 9),
    (display(1920, 1080, 144), 8),
    (display(1920, 1080, 165), 4),
    (display(1920, 1080, 240), 5),
    (display(1920, 1200, 60), 1),
    (display(2560, 1440, 59), 2),
    (display(2560, 1440, 60), 7),
    (display(2560, 1440, 144), 16),
    (display(2560, 1440, 165), 13),
    (display(2560, 1440, 240), 6),
    (display(3440, 1440, 100), 2),
    (display(3440, 1440, 144), 4),
    (display(3440, 1440, 165), 2),
    (display(3840, 2160, 60), 10),
    (display(3840, 2160, 120), 3),
    (display(3840, 2160, 144), 4),
];

/// AMD pads its names with spaces to 47 characters. Intel put two spaces
/// before "CPU" in the i5-4460's.
#[rustfmt::skip]
const PCS: &[(Pc, u32)] = &[
    (pc("Intel(R) Core(TM) i5-4460  CPU @ 3.20GHz", "NVIDIA GeForce GTX 960", MODEST), 16),
    (pc("Intel(R) Core(TM) i5-4590 CPU @ 3.30GHz", "NVIDIA GeForce GTX 970", MODEST), 9),
    (pc("Intel(R) Core(TM) i7-4790K CPU @ 4.00GHz", "NVIDIA GeForce GTX 970", MODEST), 9),
    (pc("Intel(R) Core(TM) i5-6600K CPU @ 3.50GHz", "NVIDIA GeForce GTX 1060 6GB", MODEST), 71),
    (pc("Intel(R) Core(TM) i7-6700K CPU @ 4.00GHz", "NVIDIA GeForce GTX 1070", MODEST), 61),
    (pc("Intel(R) Core(TM) i5-7500 CPU @ 3.40GHz", "NVIDIA GeForce GTX 1050 Ti", MODEST), 112),
    (pc("Intel(R) Core(TM) i7-7700K CPU @ 4.20GHz", "NVIDIA GeForce GTX 1080 Ti", USUAL), 30),
    (pc("Intel(R) Core(TM) i5-8400 CPU @ 2.80GHz", "NVIDIA GeForce GTX 1060 6GB", MODEST), 72),
    (pc("Intel(R) Core(TM) i7-8700K CPU @ 3.70GHz", "NVIDIA GeForce GTX 1080", USUAL), 39),
    (pc("Intel(R) Core(TM) i5-9400F CPU @ 2.90GHz", "NVIDIA GeForce GTX 1650", MODEST), 241),
    (pc("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz", "NVIDIA GeForce RTX 2070 SUPER", USUAL), 68),
    (pc("Intel(R) Core(TM) i9-9900K CPU @ 3.60GHz", "NVIDIA GeForce RTX 2080 SUPER", USUAL), 25),
    (pc("Intel(R) Core(TM) i5-10400F CPU @ 2.90GHz", "NVIDIA GeForce GTX 1660 SUPER", MODEST), 136),
    (pc("Intel(R) Core(TM) i7-10700K CPU @ 3.80GHz", "NVIDIA GeForce RTX 3080", FAST), 137),
    (pc("11th Gen Intel(R) Core(TM) i5-11400F @ 2.60GHz", "NVIDIA GeForce RTX 3060 Ti", USUAL), 210),
    (pc("12th Gen Intel(R) Core(TM) i5-12400F", "NVIDIA GeForce RTX 3060", USUAL), 187),
    (pc("12th Gen Intel(R) Core(TM) i7-12700K", "NVIDIA GeForce RTX 3070 Ti", FAST), 90),
    (pc("13th Gen Intel(R) Core(TM) i5-13400F", "NVIDIA GeForce RTX 4060 Ti", USUAL), 222),
    (pc("13th Gen Intel(R) Core(TM) i5-13600K", "NVIDIA GeForce RTX 4070 Ti", FAST), 88),
    (pc("13th Gen Intel(R) Core(TM) i7-13700K", "NVIDIA GeForce RTX 4070", FAST), 168),
    (pc("Intel(R) Core(TM) i5-14400F", "NVIDIA GeForce RTX 5060", USUAL), 320),
    (pc("Intel(R) Core(TM) i7-14700K", "NVIDIA GeForce RTX 4080 SUPER", FAST), 62),
    (pc("AMD Ryzen 5 2600 Six-Core Processor            ", "Radeon RX 580 Series", MODEST), 56),
    (pc("AMD Ryzen 7 2700X Eight-Core Processor         ", "NVIDIA GeForce GTX 1070 Ti", MODEST), 20),
    (pc("AMD Ryzen 5 3600 6-Core Processor              ", "NVIDIA GeForce RTX 2060", USUAL), 158),
    (pc("AMD Ryzen 7 3700X 8-Core Processor             ", "AMD Radeon RX 5700 XT", USUAL), 55),
    (pc("AMD Ryzen 5 5500                               ", "NVIDIA GeForce RTX 3050", MODEST), 326),
    (pc("AMD Ryzen 5 5600 6-Core Processor              ", "AMD Radeon RX 6600", USUAL), 84),
    (pc("AMD Ryzen 5 5600X 6-Core Processor             ", "NVIDIA GeForce RTX 3060", USUAL), 187),
    (pc("AMD Ryzen 7 5700X 8-Core Processor             ", "NVIDIA GeForce RTX 4060", USUAL), 344),
    (pc("AMD Ryzen 7 5800X 8-Core Processor             ", "NVIDIA GeForce RTX 3070", USUAL), 196),
    (pc("AMD Ryzen 7 5800X3D 8-Core Processor           ", "AMD Radeon RX 6800 XT", FAST), 24),
    (pc("AMD Ryzen 9 5900X 12-Core Processor            ", "AMD Radeon RX 6700 XT", USUAL), 56),
    (pc("AMD Ryzen 5 7600X 6-Core Processor             ", "AMD Radeon RX 7700 XT", FAST), 24),
    (pc("AMD Ryzen 7 7700X 8-Core Processor             ", "NVIDIA GeForce RTX 4070 SUPER", FAST), 142),
    (pc("AMD Ryzen 7 7800X3D 8-Core Processor           ", "AMD Radeon RX 7800 XT", FAST), 63),
    (pc("AMD Ryzen 7 7800X3D 8-Core Processor           ", "NVIDIA GeForce RTX 5070 Ti", FAST), 195),
    (pc("AMD Ryzen 5 9600X 6-Core Processor             ", "NVIDIA GeForce RTX 5060 Ti", USUAL), 274),
    (pc("AMD Ryzen 7 9700X 8-Core Processor             ", "AMD Radeon RX 9070", FAST), 24),
    (pc("AMD Ryzen 7 9800X3D 8-Core Processor           ", "NVIDIA GeForce RTX 5070", FAST), 391),
    (pc("AMD Ryzen 7 9800X3D 8-Core Processor           ", "NVIDIA GeForce RTX 5080", FAST), 184),
];

/// Usual sizes for a game's window on a larger desktop.
const WINDOWS: &[([u32; 2], u32)] = &[
    ([800, 600], 2),
    ([1024, 768], 8),
    ([1280, 720], 5),
    ([1280, 960], 5),
    ([1280, 1024], 5),
    ([1440, 900], 3),
    ([1600, 900], 6),
    ([1600, 1200], 3),
    ([1680, 1050], 2),
    ([1920, 1080], 14),
    ([2560, 1440], 8),
];

pub fn generate(rng: &mut impl Rng) -> (&'static Pc, Display) {
    let pc = weighted(PCS, rng);
    (pc, *weighted(pc.displays, rng))
}

/// The size of the game's window: all of the desktop, or a usual smaller one.
pub fn window(desktop: [u32; 2], rng: &mut impl Rng) -> [u32; 2] {
    if rng.gen_ratio(9, 20) {
        return desktop;
    }
    let smaller: Vec<_> = WINDOWS
        .iter()
        .copied()
        .filter(|&(size, _)| size[0] <= desktop[0] && size[1] < desktop[1])
        .collect();
    *weighted(&smaller, rng)
}

#[cfg(test)]
pub fn all() -> impl Iterator<Item = (&'static Pc, Display)> {
    PCS.iter()
        .flat_map(|(pc, _)| pc.displays.iter().map(move |&(display, _)| (pc, display)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};
    use std::collections::HashSet;

    #[test]
    fn every_pc_is_listed_once_and_amd_names_are_padded() {
        let pairs: HashSet<_> = PCS
            .iter()
            .map(|(pc, _)| (pc.cpu, pc.graphics_card))
            .collect();
        assert_eq!(pairs.len(), PCS.len());
        assert!(PCS.len() >= 40);
        for (pc, _) in PCS {
            if pc.cpu.starts_with("AMD") {
                assert_eq!(pc.cpu.len(), 47, "{}", pc.cpu);
            } else {
                assert_eq!(pc.cpu.trim(), pc.cpu);
            }
        }
    }

    #[test]
    fn a_window_fits_every_desktop() {
        let mut rng = StdRng::seed_from_u64(1);
        for (_, display) in all() {
            for _ in 0..50 {
                let window = window(display.size, &mut rng);
                assert!(window[0] <= display.size[0] && window[1] <= display.size[1]);
            }
        }
    }
}
