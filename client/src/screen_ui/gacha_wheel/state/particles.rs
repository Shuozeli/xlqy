//! The sparks of a reveal.

use super::*;

impl GachaWheelState {
    pub(super) fn next_f32(&mut self) -> f32 {
        // Fast deterministic SplitMix64 for particle trajectories (zero RNG lock).
        self.rng_state = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        ((z >> 40) as f32) / ((1u32 << 24) as f32)
    }

    pub fn spawn_mythic_burst(&mut self, origin: Place) {
        self.shake_power = 7.5;
        self.spawn_burst(origin, 72, [255, 224, 118], 235.0);
        self.spawn_burst(origin, 44, [255, 168, 56], 175.0);
        self.shockwaves.push(Shockwave {
            x: origin[0],
            y: origin[1],
            r: 12.0,
            max_r: 230.0,
            life: 0.0,
            max_life: 0.65,
            color: [255, 224, 118],
        });
        self.shockwaves.push(Shockwave {
            x: origin[0],
            y: origin[1],
            r: 8.0,
            max_r: 165.0,
            life: 0.0,
            max_life: 0.45,
            color: [255, 248, 210],
        });
    }

    pub fn spawn_rare_burst(&mut self, origin: Place) {
        self.shake_power = 3.2;
        self.spawn_burst(origin, 46, [206, 152, 255], 185.0);
        self.shockwaves.push(Shockwave {
            x: origin[0],
            y: origin[1],
            r: 10.0,
            max_r: 155.0,
            life: 0.0,
            max_life: 0.52,
            color: [198, 144, 248],
        });
    }

    pub fn spawn_burst(&mut self, origin: Place, count: usize, color: Rgb, max_speed: f32) {
        let cap = 160usize;
        for _ in 0..count {
            if self.particles.len() >= cap {
                self.particles.remove(0);
            }
            let ang = self.next_f32() * TAU;
            let spd = (0.28 + 0.72 * self.next_f32()) * max_speed;
            let life = 0.45 + 0.55 * self.next_f32();
            let size = 2.0 + 3.2 * self.next_f32();
            let gravity = 120.0 + 90.0 * self.next_f32();
            self.particles.push(Particle {
                x: origin[0],
                y: origin[1],
                vx: ang.cos() * spd,
                vy: ang.sin() * spd - 24.0,
                size,
                life: 0.0,
                max_life: life,
                color,
                gravity,
            });
        }
    }
}
