//! Audio & atmosphere engine built on `game_kit_host::audio`:
//! - Procedural tropical island kalimba/marimba BGM + ocean surf + 3D campfire ambient bed (`PcmSource`)
//! - Crisp synthesized SFX presets (`chop`, `step`, `coin`, `ui_move`, `ui_ok`, `ui_cancel`, `chest`, `build`, `rep_up`, `rep_down`, `portal`)
//! - Background-thread decoding for `.wav` / `.ogg` clips from `.gbx` packages (zero ALSA/decode stalls on V30!)
//! - 3D distance attenuation & gentle stereo panning

use game_kit_host::audio::{decode_audio_auto, decode_wav_pcm, AudioClip, AudioMixer, PcmSource, OUTPUT_SAMPLE_RATE};
use game_kit_host::sdl::SdlWindow;
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicU32, Ordering},
    Arc,
};

/// Shared atomic parameters updated smoothly from the main thread to modulate the streaming BGM/ambience.
#[derive(Default)]
struct AmbienceParams {
    /// Campfire proximity `[0.0..1.0]` stored as `f32::to_bits`.
    campfire_gain_bits: AtomicU32,
    /// Ocean surf proximity `[0.0..1.0]` stored as `f32::to_bits`.
    surf_gain_bits: AtomicU32,
    /// Night factor `[0.0..1.0]` (softer, warmer lullaby tempo at night).
    night_bits: AtomicU32,
}

impl AmbienceParams {
    fn set(&self, campfire: f32, surf: f32, night: f32) {
        self.campfire_gain_bits
            .store(campfire.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.surf_gain_bits
            .store(surf.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
        self.night_bits
            .store(night.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    fn load(&self) -> (f32, f32, f32) {
        (
            f32::from_bits(self.campfire_gain_bits.load(Ordering::Relaxed)),
            f32::from_bits(self.surf_gain_bits.load(Ordering::Relaxed)),
            f32::from_bits(self.night_bits.load(Ordering::Relaxed)),
        )
    }
}

/// Real-time procedural multi-genre BGM synthesizer (`PcmSource`) supporting
/// `"island"`, `"dungeon"`, `"neon"`, and `"coop"` themes — zero audio files required!
struct ThemeBgmSource {
    theme: u8, // 0=island, 1=dungeon, 2=neon, 3=coop
    sample_idx: u64,
    rng: u64,
    surf_lp: f32,
    fire_lp: f32,
    params: Arc<AmbienceParams>,
}

impl ThemeBgmSource {
    fn new(theme_name: &str, params: Arc<AmbienceParams>) -> Self {
        let theme = match theme_name.trim().to_ascii_lowercase().as_str() {
            "dungeon" | "arpg" | "crypt" => 1,
            "neon" | "shooter" | "cyber" => 2,
            "coop" | "temple" | "spark" => 3,
            "tactics" | "srpg" => 4,
            "sushi" | "overeaten" | "dining" => 5,
            _ => 0,
        };
        Self {
            theme,
            sample_idx: 0,
            rng: 0x9E37_79B9_7F4A_7C15,
            surf_lp: 0.0,
            fire_lp: 0.0,
            params,
        }
    }

    #[inline]
    fn next_noise(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let bits = ((self.rng >> 40) as u32) as f32 / (u32::MAX >> 8) as f32;
        bits * 2.0 - 1.0
    }
}

impl PcmSource for ThemeBgmSource {
    fn read_stereo_i16(&mut self, out: &mut [i16]) -> usize {
        const ISLAND_MEL: [f32; 16] = [
            261.63, 329.63, 392.00, 523.25, 440.00, 392.00, 329.63, 0.0,
            293.66, 392.00, 440.00, 587.33, 523.25, 440.00, 392.00, 0.0,
        ];
        const ISLAND_BASS: [f32; 4] = [130.81, 146.83, 164.81, 130.81];

        // Atmospheric D-minor Torchlight/Diablo dungeon lute & sub-drone
        const DUNGEON_MEL: [f32; 16] = [
            293.66, 349.23, 440.00, 415.30, 349.23, 329.63, 293.66, 0.0,
            220.00, 293.66, 349.23, 329.63, 261.63, 246.94, 220.00, 0.0,
        ];
        const DUNGEON_BASS: [f32; 4] = [73.42, 87.31, 82.41, 73.42];

        // Driving E-minor synthwave twin-stick shooter pulse
        const NEON_MEL: [f32; 16] = [
            329.63, 0.0, 392.00, 493.88, 659.25, 493.88, 392.00, 440.00,
            329.63, 0.0, 440.00, 523.25, 587.33, 523.25, 493.88, 392.00,
        ];
        const NEON_BASS: [f32; 4] = [82.41, 82.41, 98.00, 110.00];

        // Bright playful G-major co-op puzzle marimba
        const COOP_MEL: [f32; 16] = [
            392.00, 493.88, 587.33, 783.99, 659.25, 587.33, 493.88, 587.33,
            440.00, 523.25, 659.25, 783.99, 659.25, 587.33, 493.88, 0.0,
        ];
        const COOP_BASS: [f32; 4] = [196.00, 164.81, 130.81, 146.83];

        // Noble tactical harp/horn march (SRPG)
        const TACTICS_MEL: [f32; 16] = [
            329.63, 392.00, 493.88, 587.33, 493.88, 440.00, 392.00, 0.0,
            293.66, 392.00, 440.00, 523.25, 493.88, 392.00, 329.63, 0.0,
        ];
        const TACTICS_BASS: [f32; 4] = [164.81, 146.83, 130.81, 146.83];

        // Lively Japanese Hirajoshi pentatonic sushi-bar koto/marimba
        const SUSHI_MEL: [f32; 16] = [
            440.00, 493.88, 523.25, 659.25, 698.46, 659.25, 523.25, 493.88,
            440.00, 523.25, 659.25, 880.00, 698.46, 659.25, 523.25, 0.0,
        ];
        const SUSHI_BASS: [f32; 4] = [220.00, 174.61, 164.81, 220.00];

        let sr = OUTPUT_SAMPLE_RATE as f32;
        let (fire_gain, surf_gain, night) = self.params.load();
        let step_secs = match self.theme {
            1 => 0.48,
            2 => 0.16,
            3 => 0.28,
            4 => 0.36,
            5 => 0.22,
            _ => 0.42 + night * 0.14,
        };
        let step_samples = (step_secs * sr) as u64;
        let frames = out.len() / 2;

        for f in 0..frames {
            let s = self.sample_idx;
            self.sample_idx = s.wrapping_add(1);
            let t = s as f32 / sr;
            let step_idx = ((s / step_samples) as usize) % 16;
            let local_t = (s % step_samples) as f32 / sr;
            let bass_idx = ((s / (step_samples * 4)) as usize) % 4;
            let bass_t = (s % (step_samples * 4)) as f32 / sr;

            let (l, r) = match self.theme {
                1 => {
                    // Dungeon: warm torch crackle + moody lute arpeggio + deep drone
                    let n = self.next_noise();
                    let pop = if n > 0.997 { n * 0.35 } else { 0.0 };
                    self.fire_lp += (n - self.fire_lp) * 0.06;
                    let torch = (self.fire_lp * 0.05 + pop) * (0.35 + fire_gain * 0.45);
                    let freq = DUNGEON_MEL[step_idx];
                    let pluck = if freq > 1.0 {
                        let env = (-local_t * 4.5).exp() * (local_t * 80.0).min(1.0);
                        ((std::f32::consts::TAU * freq * local_t).sin()
                            + (std::f32::consts::TAU * freq * 3.0 * local_t).sin() * 0.12)
                            * env
                            * 0.12
                    } else {
                        0.0
                    };
                    let bf = DUNGEON_BASS[bass_idx];
                    let drone = (std::f32::consts::TAU * bf * t).sin() * 0.09
                        + (std::f32::consts::TAU * bf * 1.5 * t).sin() * 0.03;
                    let pan = ((step_idx as f32 / 15.0) - 0.5) * 0.35;
                    (torch + drone + pluck * (1.0 - pan), torch + drone + pluck * (1.0 + pan))
                }
                2 => {
                    // Neon shooter: crisp synthwave saw/pulse lead + punchy 8th bass + hihat tick
                    let freq = NEON_MEL[step_idx];
                    let lead = if freq > 1.0 {
                        let env = (-local_t * 11.0).exp() * (local_t * 140.0).min(1.0);
                        let p = (std::f32::consts::TAU * freq * local_t).sin();
                        let sq = if p >= 0.0 { 0.55 } else { -0.55 };
                        (p * 0.65 + sq * 0.35) * env * 0.095
                    } else {
                        0.0
                    };
                    let bf = NEON_BASS[bass_idx];
                    let bass_env = (-local_t * 9.0).exp();
                    let bass = (std::f32::consts::TAU * bf * t).sin() * bass_env * 0.11;
                    let n = self.next_noise();
                    let hat = if step_idx % 2 == 1 {
                        n * (-local_t * 45.0).exp() * 0.035
                    } else {
                        0.0
                    };
                    let pan = if step_idx % 2 == 0 { -0.18 } else { 0.18 };
                    (bass + hat + lead * (1.0 - pan), bass + hat + lead * (1.0 + pan))
                }
                3 => {
                    // Co-op temple: sparkling cheerful marimba + gentle breeze
                    let freq = COOP_MEL[step_idx];
                    let bell = if freq > 1.0 {
                        let env = (-local_t * 7.5).exp() * (local_t * 120.0).min(1.0);
                        ((std::f32::consts::TAU * freq * local_t).sin()
                            + (std::f32::consts::TAU * freq * 2.0 * local_t).sin() * 0.25)
                            * env
                            * 0.115
                    } else {
                        0.0
                    };
                    let bf = COOP_BASS[bass_idx];
                    let bass_env = (-bass_t * 2.4).exp() * (bass_t * 30.0).min(1.0);
                    let bass = (std::f32::consts::TAU * bf * bass_t).sin() * bass_env * 0.075;
                    let pan = ((step_idx as f32 / 15.0) - 0.5) * 0.40;
                    (bass + bell * (1.0 - pan), bass + bell * (1.0 + pan))
                }
                4 | 5 => {
                    let mel = if self.theme == 4 { &TACTICS_MEL } else { &SUSHI_MEL };
                    let btbl = if self.theme == 4 { &TACTICS_BASS } else { &SUSHI_BASS };
                    let freq = mel[step_idx];
                    let pluck = if freq > 1.0 {
                        let decay = if self.theme == 4 { 5.2 } else { 9.5 };
                        let env = (-local_t * decay).exp() * (local_t * 130.0).min(1.0);
                        ((std::f32::consts::TAU * freq * local_t).sin()
                            + (std::f32::consts::TAU * freq * 2.0 * local_t).sin() * 0.28)
                            * env
                            * 0.115
                    } else {
                        0.0
                    };
                    let bf = btbl[bass_idx];
                    let bass_env = (-bass_t * 2.2).exp() * (bass_t * 25.0).min(1.0);
                    let bass = (std::f32::consts::TAU * bf * bass_t).sin() * bass_env * 0.08;
                    let pan = ((step_idx as f32 / 15.0) - 0.5) * 0.35;
                    (bass + pluck * (1.0 - pan), bass + pluck * (1.0 + pan))
                }
                _ => {
                    // Island: kalimba + surf + campfire
                    let n = self.next_noise();
                    self.surf_lp += (n - self.surf_lp) * 0.018;
                    let wave_env = 0.45 + 0.55 * (t * 0.55).sin().powi(2);
                    let surf = self.surf_lp * wave_env * (0.08 + 0.14 * surf_gain);
                    let pop = if n > 0.9965 { n * 0.42 } else { 0.0 };
                    self.fire_lp += (n - self.fire_lp) * 0.08;
                    let fire = (self.fire_lp * 0.08 + pop) * fire_gain;
                    let freq = ISLAND_MEL[step_idx];
                    let pluck = if freq > 1.0 {
                        let env = (-local_t * 6.5).exp() * (local_t * 95.0).min(1.0);
                        let fund = (std::f32::consts::TAU * freq * local_t).sin();
                        let over = (std::f32::consts::TAU * freq * 2.0 * local_t).sin() * 0.22;
                        (fund + over) * env * 0.12
                    } else {
                        0.0
                    };
                    let bass_f = ISLAND_BASS[bass_idx];
                    let bass_env = (-bass_t * 1.4).exp() * (bass_t * 15.0).min(1.0);
                    let bass = (std::f32::consts::TAU * bass_f * bass_t).sin() * bass_env * 0.07;
                    let pan = ((step_idx as f32 / 15.0) - 0.5) * 0.35;
                    (
                        surf * 1.04 + fire + bass + pluck * (1.0 - pan),
                        surf * 0.96 + fire + bass + pluck * (1.0 + pan),
                    )
                }
            };

            out[f * 2] = (l.clamp(-0.95, 0.95) * 24000.0) as i16;
            out[f * 2 + 1] = (r.clamp(-0.95, 0.95) * 24000.0) as i16;
        }
        frames * 2
    }

    fn is_finished(&self) -> bool {
        false
    }

    fn current_label(&self) -> Option<String> {
        Some(match self.theme {
            1 => "dungeon_ambience".into(),
            2 => "neon_synthwave".into(),
            3 => "coop_marimba".into(),
            _ => "island_kalimba_ambience".into(),
        })
    }
}

/// Seamless looping `PcmSource` playing any custom decoded `.ogg` / `.wav` BGM track from a `.gbx` package.
struct LoopingClipSource {
    clip: Arc<AudioClip>,
    pos: usize,
    label: String,
}

impl PcmSource for LoopingClipSource {
    fn read_stereo_i16(&mut self, out: &mut [i16]) -> usize {
        let len = self.clip.samples.len();
        if len < 2 {
            out.fill(0);
            return out.len();
        }
        for s in out.iter_mut() {
            *s = self.clip.samples[self.pos];
            self.pos += 1;
            if self.pos >= len {
                self.pos = 0;
            }
        }
        out.len()
    }

    fn is_finished(&self) -> bool {
        false
    }

    fn current_label(&self) -> Option<String> {
        Some(self.label.clone())
    }
}

/// High-level audio manager for `runtime-gizbox`.
pub struct AudioSystem {
    mixer: AudioMixer,
    params: Arc<AmbienceParams>,
    synth_clips: HashMap<String, AudioClip>,
    listener_x: f32,
    listener_z: f32,
    bgm_started: bool,
}

impl AudioSystem {
    pub fn disabled() -> Self {
        let mut sys = Self {
            mixer: AudioMixer::disabled(),
            params: Arc::new(AmbienceParams::default()),
            synth_clips: HashMap::new(),
            listener_x: 0.0,
            listener_z: 0.0,
            bgm_started: false,
        };
        sys.build_synth_bank();
        sys
    }

    pub fn try_open(window: &SdlWindow) -> Self {
        let mixer = AudioMixer::try_open(window);
        let mut sys = Self {
            mixer,
            params: Arc::new(AmbienceParams::default()),
            synth_clips: HashMap::new(),
            listener_x: 0.0,
            listener_z: 0.0,
            bgm_started: false,
        };
        sys.build_synth_bank();
        sys
    }

    pub fn is_active(&self) -> bool {
        self.mixer.is_active()
    }

    pub fn is_muted(&self) -> bool {
        self.mixer.is_muted()
    }

    pub fn toggle_mute(&mut self, window: &SdlWindow) {
        self.mixer.toggle_mute(window);
    }

    pub fn start_island_bgm(&mut self, gain: f32) {
        self.start_bgm_theme("island", gain);
    }

    pub fn start_bgm_theme(&mut self, theme: &str, gain: f32) {
        self.bgm_started = true;
        let src = ThemeBgmSource::new(theme, Arc::clone(&self.params));
        self.mixer.play_music_source(Box::new(src), gain.clamp(0.0, 1.0), 1.0, None);
    }

    /// Decodes a custom `.ogg` (Ogg Vorbis) or `.wav` (RIFF PCM) track from `.gbx` bytes and streams it as looping BGM.
    pub fn start_bgm_bytes(&mut self, label: &str, bytes: &[u8], gain: f32) -> Result<(), String> {
        let clip = Arc::new(decode_audio_auto(bytes)?);
        self.bgm_started = true;
        let src = LoopingClipSource {
            clip,
            pos: 0,
            label: label.to_string(),
        };
        self.mixer.play_music_source(Box::new(src), gain.clamp(0.0, 1.0), 1.0, None);
        Ok(())
    }

    /// Decodes (once, cached by `key`) and plays a custom `.ogg` or `.wav` SFX clip from `.gbx` bytes.
    pub fn play_sfx_bytes(&mut self, key: &str, bytes: &[u8], volume: f32) -> Result<(), String> {
        if !self.synth_clips.contains_key(key) {
            let clip = decode_audio_auto(bytes)?;
            self.synth_clips.insert(key.to_string(), clip);
        }
        self.play_sfx(key, volume);
        Ok(())
    }

    pub fn set_listener(&mut self, x: f32, z: f32, campfire_prox: f32, surf_prox: f32, night: f32) {
        self.listener_x = x;
        self.listener_z = z;
        self.params.set(campfire_prox, surf_prox, night);
    }

    /// Plays a built-in synthesized SFX preset (`chop`, `step`, `coin`, `ui_move`, `ui_ok`,
    /// `ui_cancel`, `chest`, `build`, `rep_up`, `rep_down`, `portal`).
    pub fn play_sfx(&mut self, name: &str, volume: f32) {
        if let Some(clip) = self.synth_clips.get(name) {
            self.mixer.play_clip(clip.clone(), volume.clamp(0.0, 1.2));
        }
    }

    /// Plays an SFX with inverse-distance 3D attenuation relative to the player/listener.
    pub fn play_sfx_3d(&mut self, name: &str, wx: f32, wz: f32, volume: f32) {
        let dist = (wx - self.listener_x).hypot(wz - self.listener_z);
        let atten = (1.0 / (1.0 + dist * 0.14)).clamp(0.0, 1.0);
        if atten > 0.04 {
            self.play_sfx(name, volume * atten);
        }
    }

    /// Decodes a WAV clip from in-memory `.gbx` bytes and registers it under `name`.
    pub fn register_wav_bytes(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let clip = decode_wav_pcm(bytes)?;
        self.synth_clips.insert(name.to_string(), clip);
        Ok(())
    }

    /// Pumps the underlying `game-kit-host` audio queue (call once per frame).
    pub fn pump(&mut self, window: &SdlWindow, _dt: f32) {
        self.mixer.pump(window);
    }

    fn build_synth_bank(&mut self) {
        self.synth_clips.insert("ui_move".into(), synth_tone(580.0, 640.0, 0.045, 0.30, false));
        self.synth_clips.insert("ui_ok".into(), synth_chord(&[523.25, 659.25], 0.11, 0.38));
        self.synth_clips.insert("ui_cancel".into(), synth_tone(360.0, 240.0, 0.09, 0.30, false));
        self.synth_clips.insert("coin".into(), synth_chord(&[1174.66, 1567.98], 0.16, 0.42));
        self.synth_clips.insert("chop".into(), synth_tone(190.0, 72.0, 0.12, 0.55, true));
        self.synth_clips.insert("step".into(), synth_tone(120.0, 75.0, 0.055, 0.18, true));
        self.synth_clips.insert("build".into(), synth_chord(&[261.63, 392.0, 523.25], 0.22, 0.45));
        self.synth_clips.insert("chest".into(), synth_chord(&[440.0, 554.37, 659.25, 880.0], 0.32, 0.45));
        self.synth_clips.insert("rep_up".into(), synth_chord(&[523.25, 659.25, 783.99, 1046.5], 0.36, 0.45));
        self.synth_clips.insert("rep_down".into(), synth_tone(290.0, 175.0, 0.28, 0.42, false));
        self.synth_clips.insert("portal".into(), synth_tone(320.0, 740.0, 0.28, 0.36, false));
        // Multi-genre Combat, ARPG, Shooter & Co-op SFX bank
        self.synth_clips.insert("slash".into(), synth_tone(420.0, 140.0, 0.11, 0.48, true));
        self.synth_clips.insert("whirlwind".into(), synth_tone(310.0, 560.0, 0.22, 0.46, true));
        self.synth_clips.insert("fireball".into(), synth_tone(260.0, 95.0, 0.24, 0.54, true));
        self.synth_clips.insert("gun".into(), synth_tone(780.0, 160.0, 0.085, 0.48, true));
        self.synth_clips.insert("shotgun".into(), synth_tone(320.0, 58.0, 0.18, 0.68, true));
        self.synth_clips.insert("laser".into(), synth_tone(1280.0, 380.0, 0.14, 0.42, false));
        self.synth_clips.insert("hit".into(), synth_tone(210.0, 82.0, 0.09, 0.50, true));
        self.synth_clips.insert("crit".into(), synth_chord(&[587.33, 880.0, 1174.66], 0.18, 0.52));
        self.synth_clips.insert("hurt".into(), synth_tone(185.0, 90.0, 0.16, 0.54, true));
        self.synth_clips.insert("dash".into(), synth_tone(280.0, 620.0, 0.11, 0.36, true));
        self.synth_clips.insert("loot".into(), synth_chord(&[659.25, 880.0, 1318.5], 0.28, 0.50));
        self.synth_clips.insert("plate".into(), synth_chord(&[392.0, 587.33], 0.16, 0.44));
        self.synth_clips.insert("bridge".into(), synth_chord(&[329.63, 493.88, 659.25, 987.77], 0.36, 0.46));
        self.synth_clips.insert("victory".into(), synth_chord(&[523.25, 659.25, 783.99, 1046.5], 0.52, 0.55));
        self.synth_clips.insert("gameover".into(), synth_tone(260.0, 110.0, 0.48, 0.48, false));
        // Tactics SRPG & Overeaten Dining SFX
        self.synth_clips.insert("tile_move".into(), synth_tone(640.0, 740.0, 0.035, 0.26, false));
        self.synth_clips.insert("turn_start".into(), synth_chord(&[392.0, 587.33, 783.99], 0.24, 0.46));
        self.synth_clips.insert("eat".into(), synth_tone(340.0, 520.0, 0.09, 0.42, true));
        self.synth_clips.insert("gulp".into(), synth_chord(&[440.0, 659.25], 0.14, 0.44));
        self.synth_clips.insert("combo".into(), synth_chord(&[587.33, 783.99, 1046.5], 0.20, 0.48));
        self.synth_clips.insert("alarm".into(), synth_tone(880.0, 620.0, 0.16, 0.46, false));
        // Nature, Animal Taming & Homestead SFX
        self.synth_clips.insert("tame".into(), synth_chord(&[523.25, 659.25, 783.99, 1046.5, 1318.5], 0.42, 0.50));
        self.synth_clips.insert("sheep".into(), synth_tone(330.0, 390.0, 0.22, 0.34, false));
        self.synth_clips.insert("wolf".into(), synth_tone(240.0, 145.0, 0.28, 0.44, true));
        self.synth_clips.insert("sleep".into(), synth_chord(&[261.63, 329.63, 392.0, 493.88], 0.55, 0.38));
    }
}

fn synth_tone(f0: f32, f1: f32, dur: f32, amp: f32, noisy: bool) -> AudioClip {
    let sr = OUTPUT_SAMPLE_RATE as f32;
    let frames = (dur * sr) as usize;
    let mut samples = Vec::with_capacity(frames * 2);
    let mut phase = 0.0f32;
    let mut rng = 0x1234_5678_9ABC_DEF0u64;
    for i in 0..frames {
        let u = i as f32 / frames.max(1) as f32;
        let freq = f0 + (f1 - f0) * u;
        phase += std::f32::consts::TAU * freq / sr;
        let env = (1.0 - u).powf(1.8) * (u * 30.0).min(1.0);
        let mut s = phase.sin();
        if noisy {
            rng = rng.wrapping_mul(6364136223846793005).wrapping_add(1);
            let n = (((rng >> 40) as u32) as f32 / (u32::MAX >> 8) as f32) * 2.0 - 1.0;
            s = s * 0.55 + n * 0.45;
        }
        let v = (s * env * amp * 30000.0).clamp(-32000.0, 32000.0) as i16;
        samples.push(v);
        samples.push(v);
    }
    AudioClip { samples }
}

fn synth_chord(freqs: &[f32], dur: f32, amp: f32) -> AudioClip {
    let sr = OUTPUT_SAMPLE_RATE as f32;
    let frames = (dur * sr) as usize;
    let mut samples = Vec::with_capacity(frames * 2);
    let norm = 1.0 / freqs.len().max(1) as f32;
    for i in 0..frames {
        let t = i as f32 / sr;
        let u = i as f32 / frames.max(1) as f32;
        let env = (1.0 - u).powf(1.5) * (u * 40.0).min(1.0);
        let mut sum = 0.0f32;
        for (k, &f) in freqs.iter().enumerate() {
            let delay = k as f32 * 0.025;
            if t >= delay {
                let lt = t - delay;
                sum += (std::f32::consts::TAU * f * lt).sin() * (-lt * 4.5).exp();
            }
        }
        let v = (sum * norm * env * amp * 30000.0).clamp(-32000.0, 32000.0) as i16;
        samples.push(v);
        samples.push(v);
    }
    AudioClip { samples }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesizes_island_atmosphere_and_sfx_cleanly() {
        let params = Arc::new(AmbienceParams::default());
        params.set(0.8, 0.5, 0.2);
        let mut src = ThemeBgmSource::new("island", params);
        let mut buf = vec![0i16; 2048];
        let n = src.read_stereo_i16(&mut buf);
        assert_eq!(n, 2048);
        assert!(buf.iter().any(|&s| s != 0));

        let sys = AudioSystem::disabled();
        assert!(sys.synth_clips.contains_key("coin"));
        assert!(sys.synth_clips.contains_key("chop"));
        assert!(sys.synth_clips.contains_key("build"));
        assert!(sys.synth_clips.contains_key("slash"));
        assert!(sys.synth_clips.contains_key("gun"));
        assert!(sys.synth_clips.contains_key("loot"));
    }
}
