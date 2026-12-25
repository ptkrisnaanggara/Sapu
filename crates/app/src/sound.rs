//! Short interface sounds, synthesised at start-up so no recordings have to be shipped.

use std::f32::consts::TAU;

const RATE: f32 = 44_100.0;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cue {
    /// Switching sections.
    Tick,
    /// Pressing the main button.
    Press,
    /// Scan finished.
    Found,
    /// Things were swept away.
    Swept,
    Problem,
}

pub const CUES: [Cue; 5] = [Cue::Tick, Cue::Press, Cue::Found, Cue::Swept, Cue::Problem];

fn mix(out: &mut Vec<f32>, start: f32, len: f32, f: impl Fn(f32) -> f32) {
    let (from, n) = ((start * RATE) as usize, (len * RATE) as usize);
    out.resize(out.len().max(from + n), 0.0);
    for i in 0..n {
        let t = i as f32 / RATE;
        // Short ramps at both ends avoid clicks.
        out[from + i] += f(t) * (t / 0.004).min(1.0) * ((len - t) / 0.02).min(1.0);
    }
}

/// Soft mallet: a fundamental with quickly fading overtones.
fn mallet(out: &mut Vec<f32>, start: f32, hz: f32, len: f32, gain: f32) {
    mix(out, start, len, |t| {
        let s = |k: f32, decay: f32| (TAU * hz * k * t).sin() * (-t * decay).exp();
        gain * (s(1.0, 5.5) + 0.32 * s(2.0, 9.0) + 0.12 * s(4.0, 18.0))
    });
}

/// One broom stroke: noise through a band that glides up and down again.
fn stroke(out: &mut Vec<f32>, start: f32, len: f32, gain: f32, seed: u32) {
    let (mut x, mut low, mut band) = (seed | 1, 0.0f32, 0.0f32);
    let noise: Vec<f32> = (0..(len * RATE) as usize)
        .map(|i| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let k = i as f32 / (len * RATE);
            let cut = 2.0 * (std::f32::consts::PI * (1100.0 + 3200.0 * (k * std::f32::consts::PI).sin()) / RATE).sin();
            low += cut * band;
            band += cut * (x as f32 / u32::MAX as f32 * 2.0 - 1.0 - low - 0.9 * band);
            band * (k * std::f32::consts::PI).sin().powi(2)
        })
        .collect();
    mix(out, start, len, |t| gain * noise[((t * RATE) as usize).min(noise.len() - 1)]);
}

/// Mono samples in -1..1.
pub fn render(cue: Cue) -> Vec<f32> {
    let mut o = vec![];
    match cue {
        Cue::Tick => mallet(&mut o, 0.0, 1318.5, 0.09, 0.10),
        Cue::Press => {
            mix(&mut o, 0.0, 0.16, |t| 0.34 * (TAU * (300.0 * t + 420.0 * t * t)).sin() * (-t * 22.0).exp());
            mallet(&mut o, 0.03, 784.0, 0.3, 0.13);
        }
        Cue::Found => {
            mallet(&mut o, 0.0, 659.3, 0.7, 0.22);
            mallet(&mut o, 0.11, 987.8, 0.9, 0.22);
        }
        Cue::Swept => {
            stroke(&mut o, 0.0, 0.30, 0.42, 7);
            stroke(&mut o, 0.24, 0.36, 0.50, 99);
            for (i, hz) in [523.3, 659.3, 784.0, 1046.5].into_iter().enumerate() {
                mallet(&mut o, 0.50 + 0.085 * i as f32, hz, 1.0, 0.19);
            }
        }
        Cue::Problem => {
            mallet(&mut o, 0.0, 311.1, 0.4, 0.26);
            mallet(&mut o, 0.13, 233.1, 0.6, 0.26);
        }
    }
    o
}

/// 16-bit mono WAV.
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let bytes = samples.len() as u32 * 2;
    let mut w = Vec::with_capacity(44 + bytes as usize);
    w.extend(b"RIFF");
    w.extend((36 + bytes).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(1u16.to_le_bytes()); // PCM
    w.extend(1u16.to_le_bytes()); // mono
    w.extend((RATE as u32).to_le_bytes());
    w.extend((RATE as u32 * 2).to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(16u16.to_le_bytes());
    w.extend(b"data");
    w.extend(bytes.to_le_bytes());
    w.extend(samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32_767.0) as i16).to_le_bytes()));
    w
}

#[cfg(target_os = "macos")]
pub struct Player(std::collections::HashMap<Cue, objc2::rc::Retained<objc2_app_kit::NSSound>>);

#[cfg(target_os = "macos")]
impl Player {
    pub fn new() -> Player {
        use objc2::AnyThread;
        Player(CUES.into_iter().filter_map(|c| {
            let data = objc2_foundation::NSData::with_bytes(&wav(&render(c)));
            Some((c, objc2_app_kit::NSSound::initWithData(objc2_app_kit::NSSound::alloc(), &data)?))
        }).collect())
    }

    pub fn play(&self, cue: Cue) {
        if let Some(s) = self.0.get(&cue) {
            s.stop(); // otherwise a sound still playing would ignore the request
            s.play();
        }
    }
}

/// Sound is only wired up on macOS; elsewhere cues are rendered for the tests alone.
#[cfg(not(target_os = "macos"))]
pub struct Player;

#[cfg(not(target_os = "macos"))]
impl Player {
    pub fn new() -> Player {
        debug_assert!(CUES.iter().all(|c| wav(&render(*c)).len() > 44));
        Player
    }
    pub fn play(&self, _: Cue) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cues_are_short_quiet_and_free_of_clicks() {
        for c in CUES {
            let s = render(c);
            let peak = s.iter().fold(0.0f32, |a, x| a.max(x.abs()));
            assert!((0.05..0.75).contains(&peak), "{c:?} puncak {peak}");
            assert!(s.len() as f32 / RATE < 2.0, "{c:?} terlalu panjang");
            assert!(s[0].abs() < 0.01 && s[s.len() - 1].abs() < 0.01, "{c:?} berbunyi klik");
            let mean = s.iter().sum::<f32>() / s.len() as f32;
            assert!(mean.abs() < 0.01, "{c:?} bergeser {mean}");
            if let Some(dir) = std::env::var_os("SAPU_WAV_DIR") {
                std::fs::write(std::path::Path::new(&dir).join(format!("{c:?}.wav")), wav(&s)).unwrap();
            }
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_accepts_every_cue() {
        assert_eq!(Player::new().0.len(), CUES.len());
    }

    #[test]
    fn wav_header_matches_the_data() {
        let w = wav(&[0.0, 1.0, -1.0]);
        assert_eq!((w.len(), &w[..4], &w[8..12]), (50, &b"RIFF"[..], &b"WAVE"[..]));
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 6);
        assert_eq!(i16::from_le_bytes(w[46..48].try_into().unwrap()), 32_767);
    }
}
