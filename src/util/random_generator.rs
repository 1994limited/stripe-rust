//! Port of `Stripe\Util\RandomGenerator`.

use rand::Rng;

/// The interface of [`RandomGenerator`], so the generator can be injected as
/// a dependency and replaced with a fake in tests (PHP mocks the class).
pub trait RandomGeneratorInterface: Send + Sync {
    /// Returns a random value between 0 and `max`.
    fn rand_float(&self, max: f64) -> f64;

    /// Returns a v4 UUID.
    fn uuid(&self) -> String;
}

/// A basic random generator.
#[derive(Clone, Copy, Debug, Default)]
pub struct RandomGenerator;

impl RandomGenerator {
    pub fn new() -> Self {
        RandomGenerator
    }

    /// Returns a random value between 0 and `max` (PHP default: `1.0`).
    pub fn rand_float(&self, max: f64) -> f64 {
        rand::thread_rng().gen_range(0.0..=1.0) * max
    }

    /// Returns a v4 UUID.
    pub fn uuid(&self) -> String {
        let bytes: [u8; 16] = rand::thread_rng().r#gen();
        let a = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let b1 = u16::from_be_bytes([bytes[4], bytes[5]]);
        let b2 = (u16::from_be_bytes([bytes[6], bytes[7]]) & 0x0FFF) | 0x4000;
        let b3 = (u16::from_be_bytes([bytes[8], bytes[9]]) & 0x3FFF) | 0x8000;
        let b4 = u16::from_be_bytes([bytes[10], bytes[11]]);
        let c = u32::from_be_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        format!("{a:08x}-{b1:04x}-{b2:04x}-{b3:04x}-{b4:04x}{c:08x}")
    }
}

impl RandomGeneratorInterface for RandomGenerator {
    fn rand_float(&self, max: f64) -> f64 {
        RandomGenerator::rand_float(self, max)
    }

    fn uuid(&self) -> String {
        RandomGenerator::uuid(self)
    }
}
