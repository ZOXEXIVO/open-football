//! The instrument: an audio graph that can make the sound of a struck ball.
//!
//! A low pulse settles as the ball rebounds. Filtered pink noise adds
//! the thud of the panel, the boot contact and a faint, diffuse tail.
//! See [`crate::sound`] for why everything is synthesised.

use crate::app::browser::Browser;
use crate::players::actors::Strike;
use log::warn;
use serde::Serialize;
use serde_json::to_string;
use std::cell::Cell;
use wasm_bindgen::JsValue;
use web_sys::{
    AudioBuffer, AudioBufferSourceNode, AudioContext, AudioContextState, AudioScheduledSourceNode,
    BiquadFilterType, GainNode, OscillatorType, StereoPannerNode,
};

/// What just happened to the ball, as the instrument cares about it.
///
/// The two halves of a pass, and the only two things this crate makes a noise
/// for. Everything a player does to the ball while it stays his — the touches
/// that carry it up the pitch — is deliberately silent; see
/// [`Soundtrack`](super::matchday::Soundtrack), which is what decides.
#[derive(Clone, Copy)]
pub enum Meeting {
    /// **Sent away**: a pass, a clearance, a shot. What it was struck with
    /// carries the colour.
    Struck(Strike),
    /// **Taken under control**: a first touch, a trap, a chest-down. The ball
    /// is being STOPPED rather than sent, so there is no crack in it — a
    /// cushioned contact is mostly the low body of the ball dying, with just
    /// enough edge left to say a boot was involved. It has to be audibly the
    /// quieter of the two: over a match the ear should hear a pass go and a
    /// pass arrive, in that order, and never mistake which was which.
    Received,
}

/// What one contact with the ball sounds like.
///
/// The page and the render worker use the same tuning. Frequencies are
/// in hertz and decay times in seconds.
struct Knock {
    /// The low pulse dies away first, leaving the panel to resonate.
    body: f32,
    panel: f32,
    fall: f32,
    /// A short, brighter band carries the texture of the striking surface.
    edge: f32,
    q: f32,
    snap: f32,
    /// Edge gain relative to the body: soft passes have less panel slap.
    edge_mix: f32,
    /// How loud the whole thing is.
    level: f32,
}

/// Both Web Audio paths play the same pulse and noise envelopes. Keep the
/// tuning here so the worker host only has to schedule the nodes.
#[derive(Serialize)]
struct ContactSound {
    body: f32,
    settled: f32,
    settle_time: f32,
    level: f32,
    attack: f32,
    pulse: f32,
    bands: [NoiseBand; 3],
}

#[derive(Serialize)]
struct NoiseBand {
    hz: f32,
    q: f32,
    level: f32,
    attack: f32,
    decay: f32,
}

impl Knock {
    /// The four surfaces a footballer meets a ball with, as
    /// [`Strike`](crate::players::actors::Strike) already tells them apart.
    ///
    /// `weight` is 0..1 — how hard it was hit, taken off the speed the ball
    /// leaves at. It moves three things at once and that is the point: a
    /// harder strike is not simply a louder one, it is brighter and it cracks
    /// rather than thumps. Scaling gain alone gives a quiet shot and a loud
    /// shot that are obviously the same sound twice.
    ///
    /// Passes need their own useful range below `DRIVEN`. A shallow ramp
    /// across the whole shot-speed range made ordinary passes almost equal
    /// in level, with the same balance of thump and slap. Open that balance
    /// through passing speeds, then retain the extra drive for hard strikes.
    fn of(meeting: Meeting, weight: f32) -> Knock {
        // How much of this was a strike at goal rather than a ball played
        // somewhere, 0..1.
        let driven = Self::driven(weight);
        match meeting {
            // Even a fast arrival has very little boot slap. Let the panel
            // carry most of the change in pace as the player absorbs it.
            Meeting::Received | Meeting::Struck(Strike::Trap) => Knock {
                body: 86.0 + 17.0 * weight,
                panel: 144.0 + 58.0 * weight,
                fall: 0.148 + 0.050 * weight,
                edge: 315.0 + 220.0 * weight,
                q: 0.70,
                snap: 0.033 + 0.025 * weight,
                edge_mix: 0.20 + 0.14 * weight,
                level: 0.13 + 0.10 * weight,
            },
            Meeting::Struck(Strike::Boot) => {
                let pass = (weight / Self::DRIVEN).clamp(0.0, 1.0);
                let pass = pass * pass * (3.0 - 2.0 * pass);
                Knock {
                    body: 96.0 + 39.0 * pass + 16.0 * driven,
                    panel: 166.0 + 80.0 * pass + 52.0 * driven,
                    fall: 0.110 + 0.070 * pass + 0.055 * driven,
                    edge: 490.0 + 935.0 * pass + 445.0 * driven,
                    q: 0.68 + 0.16 * pass,
                    snap: 0.032 + 0.042 * pass + 0.026 * driven,
                    edge_mix: 0.34 + 0.25 * pass,
                    level: 0.21 + 0.15 * pass + 0.26 * driven,
                }
            }
            // Duller and lower than any boot: a head has no hard surface on
            // it, and the sound is mostly the ball rather than the contact.
            // It gets a share of the drive — a header at goal is struck — but
            // a smaller one, because a neck cannot do what a leg does.
            Meeting::Struck(Strike::Head) => Knock {
                body: 97.0,
                panel: 158.0,
                fall: 0.200,
                edge: 395.0,
                q: 0.5,
                snap: 0.060,
                edge_mix: 0.28,
                level: 0.20 + 0.12 * weight + 0.10 * driven,
            },
            // A goalkeeper's throw and a throw-in: hands, not boots. Well
            // down, and they have to be — a match has forty-odd throw-ins in
            // it and every one of them cracking like a shot is a match that
            // sounds wrong in a way nobody can name. Nobody shoots with a
            // throw, so there is no drive in it either.
            Meeting::Struck(Strike::Throw | Strike::ThrowIn) => Knock {
                body: 81.0,
                panel: 125.0,
                fall: 0.150,
                edge: 540.0,
                q: 0.5,
                snap: 0.052,
                edge_mix: 0.25,
                level: 0.11 + 0.06 * weight,
            },
        }
    }

    /// Vary the resonance and contact texture independently on every touch.
    /// The overall level still comes from the pace of the ball.
    fn varied(mut self, tone: f32, texture: f32) -> Self {
        let tone = tone * 2.0 - 1.0;
        let texture = texture * 2.0 - 1.0;
        self.body *= 1.0 + 0.07 * tone;
        self.panel *= 1.0 + 0.20 * tone;
        self.fall *= 1.0 - 0.12 * tone;
        self.edge *= 1.0 + 0.18 * texture;
        self.edge_mix *= 1.0 + 0.20 * texture;
        self.snap *= 1.0 + 0.15 * texture;
        self
    }

    fn sound(self) -> ContactSound {
        // The brief pitch drop and the broader, lower panel resonance give
        // a pass some weight even after the initial boot slap has faded.
        let panel = NoiseBand {
            hz: self.panel,
            q: 1.05,
            level: self.level * 1.24,
            attack: 0.005,
            decay: self.fall,
        };
        let contact = NoiseBand {
            hz: self.edge,
            q: self.q,
            level: self.level * self.edge_mix,
            attack: 0.002,
            decay: self.snap,
        };
        // A slow rise blends the return from the stands into the original
        // contact without a second onset. Cushioned touches carry less of it.
        let tail = NoiseBand {
            hz: self.panel * 2.0,
            q: 0.72,
            level: self.level * (0.12 + 0.40 * self.edge_mix),
            attack: 0.040,
            decay: self.fall + 0.210,
        };
        ContactSound {
            body: self.body,
            settled: self.body * 0.70,
            settle_time: 0.022,
            level: self.level * 0.69,
            attack: 0.003,
            pulse: self.fall * 0.65,
            bands: [panel, contact, tail],
        }
    }

    /// Where the pace of a strike stops being a ball played somewhere and
    /// starts being a ball hit at goal, as a share of
    /// [`Actors::HAMMERED`](crate::players::actors::Actors).
    ///
    /// 0.55 of the p90 is about 21 metres a second, which is above a driven
    /// cross and below anything anybody would call a shot.
    const DRIVEN: f32 = 0.55;

    /// How much of a strike is drive, 0..1 — smooth across
    /// [`Self::DRIVEN`] rather than switched at it.
    ///
    /// A step here would put a cliff in the middle of the one range the ear
    /// spends the match comparing: two balls struck a metre a second apart
    /// would land a full step in level apart, which reads as two different
    /// sounds rather than as two shots. Smoothstep has zero slope at both
    /// ends, so a hard pass grows into a shot instead of becoming one.
    fn driven(weight: f32) -> f32 {
        let over = ((weight - Self::DRIVEN) / (1.0 - Self::DRIVEN)).clamp(0.0, 1.0);
        over * over * (3.0 - 2.0 * over)
    }
}

/// The audio graph, and the browser handle it hangs off.
///
/// ```text
///   one-shots --> filter --> gain --> panner --> master --> ceiling --> out
/// ```
///
/// Flat and short on purpose. `ceiling` is a limiter and only a limiter: a
/// threshold near the top of the scale and a fast attack, so it catches the
/// instant three contacts land together and does nothing at all the rest of
/// the time.
///
/// The first version of this put a proper compressor here, under a crowd bed
/// that pinned it into permanent gain reduction — and every ball sound was
/// squashed by 12 dB before it reached the output. That is what "I do not
/// hear ball interactions" was. **Nothing sustained is allowed on this bus.**
struct AudioGraph {
    context: AudioContext,
    /// Everything, so mute and the pause duck are one number.
    master: GainNode,
    /// A few seconds of pink noise, shared by every one-shot in here.
    /// Generated once when the graph is built; see [`AudioGraph::weave`].
    noise: AudioBuffer,
}

enum AudioOutput {
    Page(AudioGraph),
    Worker,
}

#[derive(Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
enum AudioCommand {
    Listen {
        level: f32,
    },
    Touch {
        knock: ContactSound,
        pan: f32,
        delay: f32,
        offset: f64,
    },
    Net {
        pan: f32,
        offset: f64,
    },
}

pub struct Mixer {
    output: AudioOutput,
    /// State for the little generator that keeps two one-shots from being
    /// bit-identical. `Cell` because everything in this file takes `&self`:
    /// the mixer is an instrument, and playing a note does not change it.
    seed: Cell<u32>,
    /// The last level sent to the master, so a setting that has not moved is
    /// not re-sent — [`Soundtrack`](super::matchday::Soundtrack) calls
    /// [`Self::listen`] on every frame, and each call would otherwise schedule
    /// an automation event on a parameter that has been at 1.0 for a minute.
    listened: Cell<f32>,
}

impl Mixer {
    pub fn open() -> Option<Self> {
        let output = if Browser::worker().is_some() {
            AudioOutput::Worker
        } else {
            AudioOutput::Page(AudioGraph::open()?)
        };
        Some(Self {
            output,
            seed: Cell::new(0x9E37_79B9),
            listened: Cell::new(f32::NAN),
        })
    }

    pub fn wake(&self) {
        if let AudioOutput::Page(graph) = &self.output {
            graph.wake();
        }
    }

    pub fn listen(&self, level: f32) {
        let level = level.clamp(0.0, 1.0);
        if (self.listened.get() - level).abs() < 0.02 {
            return;
        }
        self.listened.set(level);
        self.play(AudioCommand::Listen { level });
    }

    pub fn touch(&self, meeting: Meeting, weight: f32, pan: f32, delay: f32) {
        let knock = Knock::of(meeting, weight.clamp(0.0, 1.0)).varied(self.random(), self.random());
        self.play(AudioCommand::Touch {
            knock: knock.sound(),
            pan,
            delay,
            offset: self.somewhere(),
        });
    }

    pub fn net(&self, pan: f32) {
        self.play(AudioCommand::Net {
            pan,
            offset: self.somewhere(),
        });
    }

    fn play(&self, command: AudioCommand) {
        match &self.output {
            AudioOutput::Page(graph) => match command {
                AudioCommand::Listen { level } => graph.listen(level),
                AudioCommand::Touch {
                    knock,
                    pan,
                    delay,
                    offset,
                } => graph.touch(knock, pan, delay, offset),
                AudioCommand::Net { pan, offset } => graph.net(pan, offset),
            },
            AudioOutput::Worker => {
                if let Ok(json) = to_string(&command) {
                    Browser::dispatch("match-viewer-audio", &JsValue::from_str(&json));
                }
            }
        }
    }

    /// Seconds into the noise buffer, leaving room for the longest grain.
    fn somewhere(&self) -> f64 {
        self.random() as f64 * (AudioGraph::NOISE_SECONDS - AudioGraph::GRAIN_SECONDS) as f64
    }

    fn random(&self) -> f32 {
        let next = Self::churn(self.seed.get());
        self.seed.set(next);
        (next >> 8) as f32 / 16_777_216.0
    }

    fn churn(mut seed: u32) -> u32 {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    }
}

impl Drop for AudioGraph {
    fn drop(&mut self) {
        let _ = self.master.disconnect();
        let _ = self.context.close();
    }
}

impl AudioGraph {
    /// Seconds of noise generated when the graph is built.
    ///
    /// Only ever read in short grains from a random offset, so this is a
    /// library rather than a loop: long enough that two touches in a row never
    /// draw the same slice, small enough to stay well under a megabyte.
    const NOISE_SECONDS: f32 = 2.5;
    /// Reserve enough noise for a full shot's tail even at the last offset.
    const GRAIN_SECONDS: f32 = 0.5;

    /// How far ahead of the audio clock a sound may be scheduled at the
    /// earliest.
    ///
    /// `currentTime` advances in blocks of 128 samples, so an event scheduled
    /// at exactly `currentTime` is already in the past by the time the render
    /// quantum runs and its attack gets truncated — which on a three
    /// millisecond attack is most of the sound. A hair over two blocks is
    /// enough, and is far below anything anybody can hear as late.
    const LOOKAHEAD: f64 = 0.006;

    /// Opens the browser's audio engine and wires the graph up.
    ///
    /// `None` for any of the ways this can fail — no Web Audio at all, a
    /// context refused, a node that would not connect. Every one of them ends
    /// the same way: the replay plays silently, which is the only failure this
    /// crate is willing to have. Nothing about a football match needs sound to
    /// be legible, and a viewer is not owed a broken picture because a filter
    /// would not build.
    fn open() -> Option<Self> {
        let context = AudioContext::new()
            .inspect_err(|_| warn!("no Web Audio: the replay will be silent"))
            .ok()?;

        let out = context.destination();
        // A limiter, not a compressor — see the note on the struct.
        //
        // ⚠ **The threshold has to sit ABOVE the loudest single sound in the
        // match, not below it.** At -3 dB it was under the peak of a hard
        // shot AND under the peak of an ordinary pass, so it pulled the two
        // of them down to within a couple of decibels of each other — which
        // is a limiter doing exactly its job and destroying the one
        // distinction the mix is for. [`Knock`] is now scaled so the hardest
        // strike in football peaks just under this; what is left for the
        // limiter is the case it exists for, which is three contacts landing
        // in the same instant.
        let ceiling = context.create_dynamics_compressor().ok()?;
        ceiling.threshold().set_value(-1.0);
        ceiling.knee().set_value(1.0);
        ceiling.ratio().set_value(20.0);
        ceiling.attack().set_value(0.001);
        ceiling.release().set_value(0.10);
        ceiling.connect_with_audio_node(&out).ok()?;

        let master = context.create_gain().ok()?;
        // Silent until something asks to be heard — see [`Self::listen`]. The
        // graph is built before the first frame, and the first frame is not
        // necessarily one anybody wanted a noise on.
        master.gain().set_value(0.0);
        master.connect_with_audio_node(&ceiling).ok()?;

        let noise = Self::weave(&context)?;

        Some(Self {
            context,
            master,
            noise,
        })
    }

    /// Generates the noise every one-shot is cut from.
    ///
    /// **Pink**, not white. White noise is a hiss — rain on a window. Pink has
    /// equal energy per octave, which is both what a large number of
    /// uncorrelated sources sounds like and, filtered to a band and given a
    /// twenty-millisecond decay, what a boot striking a leather panel sounds
    /// like. The three-pole filter below is the standard economical
    /// approximation to a -3 dB per octave tilt.
    ///
    /// No loop seam to worry about: nothing here loops. Every voice takes a
    /// short grain from a random offset and stops.
    fn weave(context: &AudioContext) -> Option<AudioBuffer> {
        let rate = context.sample_rate();
        let length = (rate * Self::NOISE_SECONDS) as usize;
        let buffer = context.create_buffer(1, length as u32, rate).ok()?;

        let mut noise = vec![0.0f32; length];
        let mut seed = 0x2545_F491u32;
        let (mut b0, mut b1, mut b2) = (0.0f32, 0.0f32, 0.0f32);
        for sample in noise.iter_mut() {
            seed = Mixer::churn(seed);
            let white = (seed >> 8) as f32 / 8_388_608.0 - 1.0;
            b0 = 0.99765 * b0 + white * 0.0990460;
            b1 = 0.96300 * b1 + white * 0.2965164;
            b2 = 0.57000 * b2 + white * 1.0526913;
            *sample = (b0 + b1 + b2 + white * 0.1848) * 0.30;
        }

        buffer.copy_to_channel(&noise, 0).ok()?;
        Some(buffer)
    }

    /// Wakes the browser's audio engine when it has gone to sleep.
    ///
    /// A context opened before anybody has touched the page starts
    /// `suspended`, and one that has been left alone can be suspended again by
    /// the browser at any time. Both come back with the same call, and it is
    /// cheap enough to make on every frame it is wanted — a resume on a
    /// running context resolves immediately.
    ///
    /// The returned promise is dropped: there is nothing to do on either
    /// outcome. Either it works and the next frame is audible, or it does not,
    /// because the viewer has not interacted with the page yet — and the frame
    /// after the one where they do will be.
    fn wake(&self) {
        if self.context.state() == AudioContextState::Suspended {
            let _ = self.context.resume();
        }
    }

    /// How much of all this reaches the viewer, 0..1.
    ///
    /// Ramped rather than set: mute, unmute and the duck when the replay is
    /// paused all come through here, and a gain that jumps is a click at the
    /// exact moment somebody asked for silence.
    fn listen(&self, level: f32) {
        let now = self.context.current_time();
        let _ = self.master.gain().set_target_at_time(level, now, 0.08);
    }

    /// One contact with the ball: a touch, a pass, a header, a shot.
    ///
    /// `pan` is -1..1 across the picture and `delay` is seconds from now.
    /// The caller often knows a strike is coming before it lands (see
    /// [`Contact`](crate::players::actors::Contact)), so the sound is
    /// SCHEDULED on the audio clock rather than fired on a frame. That is
    /// worth the trouble: an impact placed by the renderer lands up to a frame
    /// late and, worse, jitters, and the ear reads jitter on a percussive
    /// sound as a different sound.
    fn touch(&self, knock: ContactSound, pan: f32, delay: f32, offset: f64) {
        let at = self.context.current_time() + (delay.max(0.0) as f64).max(Self::LOOKAHEAD);
        let Some(panner) = self.aim(pan) else {
            return;
        };

        let pulse = knock.pulse as f64;
        if let (Ok(thump), Some(gain)) = (
            self.context.create_oscillator(),
            self.envelope(&panner, at, knock.level, knock.attack as f64, pulse),
        ) {
            thump.set_type(OscillatorType::Sine);
            let frequency = thump.frequency();
            let _ = frequency.set_value_at_time(knock.body, at);
            let _ = frequency
                .exponential_ramp_to_value_at_time(knock.settled, at + knock.settle_time as f64);
            if thump.connect_with_audio_node(&gain).is_ok() {
                let _ = thump.start_with_when(at);
                let _ = thump.stop_with_when(at + pulse);
            }
        }

        let Some(source) = self.cut() else {
            return;
        };
        let mut duration = 0.0_f32;
        for band in knock.bands {
            duration = duration.max(band.decay);
            if let Some(gain) = self.envelope(
                &panner,
                at,
                band.level,
                band.attack as f64,
                band.decay as f64,
            ) {
                self.band(&source, &gain, band.hz, band.q);
            }
        }
        let _ = source.start_with_when_and_grain_offset(at, offset);
        let _ = AudioScheduledSourceNode::stop_with_when(&source, at + duration as f64);
    }

    /// The ball going into the netting: a soft, spread-out rustle rather than
    /// an impact — the half second of texture that says the ball is in rather
    /// than past the post.
    fn net(&self, pan: f32, offset: f64) {
        let now = self.context.current_time() + Self::LOOKAHEAD;
        let Some(panner) = self.aim(pan) else {
            return;
        };
        let Some(source) = self.cut() else {
            return;
        };
        let Some(gain) = self.envelope(&panner, now, 0.45, 0.012, 0.34) else {
            return;
        };
        self.band(&source, &gain, 3000.0, 0.5);
        let _ = source.start_with_when_and_grain_offset(now, offset);
        let _ = AudioScheduledSourceNode::stop_with_when(&source, now + 0.40);
    }

    fn envelope(
        &self,
        output: &StereoPannerNode,
        at: f64,
        level: f32,
        attack: f64,
        decay: f64,
    ) -> Option<GainNode> {
        let gain = self.context.create_gain().ok()?;
        let param = gain.gain();
        let _ = param.set_value_at_time(0.0001, at);
        let _ = param.linear_ramp_to_value_at_time(level, at + attack);
        let _ = param.exponential_ramp_to_value_at_time(0.0001, at + decay);
        gain.connect_with_audio_node(output).ok()?;
        Some(gain)
    }

    fn band(&self, source: &AudioBufferSourceNode, gain: &GainNode, hz: f32, q: f32) {
        let Ok(filter) = self.context.create_biquad_filter() else {
            return;
        };
        filter.set_type(BiquadFilterType::Bandpass);
        filter.frequency().set_value(hz);
        filter.q().set_value(q);
        let _ = source.connect_with_audio_node(&filter);
        let _ = filter.connect_with_audio_node(gain);
    }

    fn cut(&self) -> Option<AudioBufferSourceNode> {
        let source = self.context.create_buffer_source().ok()?;
        source.set_buffer(Some(&self.noise));
        Some(source)
    }

    /// A panner already wired into the master.
    ///
    /// The main camera sits on a touchline (see
    /// [`TvCamera`](crate::broadcast::camera::TvCamera)), so the pitch's
    /// LENGTH runs across the picture and a kick at one end really is off to
    /// one side. Held well short of hard left and right by the caller: a
    /// broadcast mix is nearly mono, and a fully panned thump reads as a fault
    /// in the headphones rather than as a position on the pitch.
    fn aim(&self, pan: f32) -> Option<StereoPannerNode> {
        let panner = self.context.create_stereo_panner().ok()?;
        panner.pan().set_value(pan.clamp(-1.0, 1.0));
        panner.connect_with_audio_node(&self.master).ok()?;
        Some(panner)
    }
}

/// The one claim in this file that is about football rather than about audio:
/// that the four surfaces sound different, and that a shot and a touch off the
/// same boot do too.
#[cfg(test)]
mod knocks {
    use super::*;
    use crate::players::actors::Actors;

    #[test]
    fn a_kick_keeps_its_low_thud_after_the_boot_slap() {
        for weight in [0.0, 0.35, Knock::DRIVEN, 1.0] {
            for tone in [0.0, 1.0] {
                let sound = Knock::of(Meeting::Struck(Strike::Boot), weight)
                    .varied(tone, 1.0)
                    .sound();
                let [panel, slap, tail] = sound.bands;
                assert!(sound.attack < sound.settle_time && sound.settle_time < sound.pulse);
                assert!(sound.settled < sound.body && sound.settled < 120.0);
                assert!(panel.hz < 360.0 && panel.q < 1.2, "avoid a hollow ring");
                assert!(slap.level < panel.level * 0.6 && slap.decay < sound.pulse);
                assert!(tail.attack > sound.settle_time && tail.level < sound.level);
            }
        }
    }

    #[test]
    fn every_contact_fits_the_last_grain_of_noise() {
        for meeting in [
            Meeting::Received,
            Meeting::Struck(Strike::Boot),
            Meeting::Struck(Strike::Head),
            Meeting::Struck(Strike::Throw),
            Meeting::Struck(Strike::ThrowIn),
            Meeting::Struck(Strike::Trap),
        ] {
            for weight in [0.0, 1.0] {
                let sound = Knock::of(meeting, weight).varied(0.0, 1.0).sound();
                for band in sound.bands {
                    assert!(band.attack < band.decay);
                    assert!(band.decay <= AudioGraph::GRAIN_SECONDS);
                }
            }
        }
    }

    #[test]
    fn passing_speeds_have_audibly_different_impacts() {
        let pass = |speed| Knock::of(Meeting::Struck(Strike::Boot), speed / Actors::HAMMERED);
        let soft = pass(6.0);
        let medium = pass(12.0);
        let firm = pass(18.0);
        for (slower, faster) in [(&soft, &medium), (&medium, &firm)] {
            let decibels = 20.0 * (faster.level / slower.level).log10();
            assert!(
                decibels > 1.0,
                "passing levels bunch together: {decibels} dB"
            );
            assert!(faster.edge > slower.edge * 1.25, "power changes the tone");
            assert!(faster.edge_mix > slower.edge_mix, "harder passes slap more");
            assert!(faster.fall > slower.fall, "soft passes have a shorter body");
            assert!(faster.snap > slower.snap, "soft passes have a shorter edge");
        }
        assert!(20.0 * (firm.level / soft.level).log10() > 3.0);
    }

    #[test]
    fn contact_variation_changes_timbre_without_hiding_pass_power() {
        let pass = |speed, tone, texture| {
            Knock::of(Meeting::Struck(Strike::Boot), speed / Actors::HAMMERED).varied(tone, texture)
        };
        let first = pass(12.0, 0.0, 0.0);
        let next = pass(12.0, 1.0, 1.0);
        assert_eq!(first.level, next.level, "power still controls the level");
        assert_ne!(first.body, next.body);
        assert_ne!(first.panel, next.panel);
        assert_ne!(first.edge, next.edge);
        assert_ne!(first.edge_mix, next.edge_mix);
        assert_ne!(first.fall, next.fall);
        assert_ne!(first.snap, next.snap);

        for tone in [0.0, 0.5, 1.0] {
            for texture in [0.0, 0.5, 1.0] {
                let soft = pass(6.0, tone, texture);
                let firm = pass(18.0, 1.0 - tone, 1.0 - texture);
                assert!(firm.level > soft.level);
                assert!(firm.body > soft.body);
                assert!(firm.edge > soft.edge);
                assert!(firm.snap > soft.snap);
                assert!(firm.fall > soft.fall);
            }
        }
    }

    #[test]
    fn a_first_touch_changes_with_pace_and_contact() {
        let soft = Knock::of(Meeting::Received, 5.0 / Actors::HAMMERED);
        let fast = Knock::of(Meeting::Received, 20.0 / Actors::HAMMERED);
        assert!(fast.level > soft.level);
        assert!(fast.panel > soft.panel);
        assert!(fast.edge > soft.edge);
        assert!(fast.snap > soft.snap);

        let first = Knock::of(Meeting::Received, 0.35).varied(0.0, 0.0);
        let next = Knock::of(Meeting::Received, 0.35).varied(1.0, 1.0);
        assert_eq!(first.level, next.level);
        assert!(next.panel > first.panel * 1.4);
        assert!(next.edge_mix > first.edge_mix * 1.3);
        assert!(next.fall < first.fall);
    }

    #[test]
    fn pass_power_blends_continuously_into_shot_power() {
        let mut last = Knock::of(Meeting::Struck(Strike::Boot), 0.0);
        for step in 1..=1000 {
            let next = Knock::of(Meeting::Struck(Strike::Boot), step as f32 / 1000.0);
            assert!(next.level >= last.level && next.level - last.level < 0.002);
            assert!(next.edge >= last.edge && next.edge - last.edge < 6.0);
            assert!(next.fall >= last.fall && next.fall - last.fall < 0.0002);
            assert!(next.snap >= last.snap && next.snap - last.snap < 0.0002);
            last = next;
        }
    }

    /// A shot is not a loud pass. It is louder, and it is brighter, and it
    /// rings for longer — scaling gain alone is what makes a synthesised
    /// impact sound synthesised.
    #[test]
    fn a_shot_is_brighter_than_a_touch_and_not_merely_louder() {
        let touch = Knock::of(Meeting::Struck(Strike::Boot), 0.0);
        let shot = Knock::of(Meeting::Struck(Strike::Boot), 1.0);
        assert!(shot.level > touch.level, "a shot is louder");
        assert!(shot.edge > touch.edge * 2.0, "a shot cracks");
        assert!(shot.snap > touch.snap, "and it rings on");
    }

    /// **The softest touch in the match still has to arrive.** A five-metre
    /// square ball is most of what happens in football, and the first cut of
    /// this put it far enough down that it could not be heard at all.
    ///
    /// An ABSOLUTE floor, deliberately, and not a share of the loudest thing
    /// in the mix. It was written as a ratio while a crowd was masking
    /// everything; there is no crowd now, so what decides whether a gentle
    /// pass can be heard is its own level against silence — and holding it as
    /// a ratio would have blocked the whole point of
    /// [`Knock::driven`](super::Knock), which is to open a gap above it.
    #[test]
    fn the_gentlest_pass_is_still_well_up_in_the_mix() {
        let softest = Knock::of(Meeting::Struck(Strike::Boot), 0.0);
        assert!(
            softest.level > 0.20,
            "a pass at {} is inaudible against silence",
            softest.level
        );
    }

    /// **A shot has to land harder than a pass.** Six decibels — a doubling
    /// of amplitude — which is plainly more without being a different sound.
    ///
    /// The weights are real: `weight` is the ball's speed over
    /// [`Actors::HAMMERED`](crate::players::actors::Actors), so 0.37 is a
    /// fourteen-metre-a-second pass and 1.0 is the hardest anybody strikes
    /// one.
    #[test]
    fn a_shot_lands_about_six_decibels_over_a_pass() {
        let pass = Knock::of(Meeting::Struck(Strike::Boot), 0.37).level;
        let shot = Knock::of(Meeting::Struck(Strike::Boot), 1.0).level;
        let decibels = 20.0 * (shot / pass).log10();
        assert!(
            (5.0..7.5).contains(&decibels),
            "a shot is {decibels:.1} dB over a pass, wanted about six"
        );
    }

    /// …and it has to stay under the limiter, or the limiter takes the six
    /// decibels straight back off again — which is what it was doing.
    ///
    /// The layers of a contact overlap at the front, so the peak that
    /// reaches the bus is worth about half again the table's figure. The
    /// ceiling is at -1 dBFS.
    #[test]
    fn the_hardest_strike_in_football_still_clears_the_ceiling() {
        let hardest = Knock::of(Meeting::Struck(Strike::Boot), 1.0);
        let peak = hardest.level * 1.45;
        assert!(peak < 0.95, "a shot peaks at {peak} and would be squashed");
    }

    /// The rise into a shot is a curve, not a step. Two balls struck a metre
    /// a second apart must not land a whole step in level apart.
    #[test]
    fn the_drive_grows_in_rather_than_switching_on() {
        assert_eq!(
            Knock::driven(Knock::DRIVEN),
            0.0,
            "nothing at the threshold"
        );
        assert_eq!(Knock::driven(1.0), 1.0, "and all of it at the top");
        // Either side of the threshold, and either side of the top, the curve
        // is flat — which is what stops it reading as two sounds.
        let just_over = Knock::driven(Knock::DRIVEN + 0.02);
        assert!(just_over < 0.02, "a cliff at the threshold: {just_over}");
        assert!(Knock::driven(0.98) > 0.99, "and one at the top");
        // …and monotone in between.
        let mut last = 0.0;
        for step in 0..=20 {
            let now = Knock::driven(step as f32 / 20.0);
            assert!(now >= last, "the drive went backwards at {step}");
            last = now;
        }
    }

    /// **The two halves of a pass have to be told apart by ear.** A move is
    /// heard as a ball going and a ball arriving, and the arrival is the
    /// quieter, duller of the two — it is the pace coming OFF the ball.
    #[test]
    fn a_reception_is_the_quieter_half_of_a_pass() {
        let sent = Knock::of(Meeting::Struck(Strike::Boot), 0.35);
        let taken = Knock::of(Meeting::Received, 0.35);
        assert!(
            taken.level < sent.level,
            "the arrival is under the departure"
        );
        assert!(taken.edge < sent.edge * 0.7, "and duller: nothing cracks");
        assert!(taken.fall > sent.fall, "the ball dies rather than leaves");
    }

    /// A header has no hard surface in it, so it must not be allowed to crack
    /// like a boot however hard the ball was moving afterwards.
    #[test]
    fn a_head_never_cracks() {
        let header = Knock::of(Meeting::Struck(Strike::Head), 1.0);
        let volley = Knock::of(Meeting::Struck(Strike::Boot), 1.0);
        assert!(header.edge < volley.edge * 0.5);
        assert!(header.level < volley.level);
    }

    /// A match has forty-odd throw-ins in it and they are the one contact
    /// nobody in the ground reacts to. Quieter than anything else, at every
    /// weight, or the mix fills up with them.
    #[test]
    fn a_throw_in_stays_out_of_the_way() {
        let loudest_throw = Knock::of(Meeting::Struck(Strike::ThrowIn), 1.0);
        let softest_boot = Knock::of(Meeting::Struck(Strike::Boot), 0.0);
        assert!(loudest_throw.level < softest_boot.level);
        assert_eq!(
            Knock::of(Meeting::Struck(Strike::Throw), 0.5).level,
            Knock::of(Meeting::Struck(Strike::ThrowIn), 0.5).level,
            "both are hands, and sound like it"
        );
    }
}
