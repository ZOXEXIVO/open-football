//! All state owned by one visit. Both hosts enqueue logical input and call
//! the same frame entry point, including while the stadium is being built.
mod stadium;
use super::bringup::Bringup;
use super::frame::{Elapsed, Frame};
use super::perf::FrameCost;
use crate::recording::requests::Requests;
use crate::render::overlay::Overlay;
use crate::render::surface::{Canvas, Surface};
use crate::render::target::Targets;
use crate::render::{
    Captions, Controls, Footprint, Grain, Held, Input, InputQueue, MatchAudio, MemoryBill,
    Playback, Players, Quality, Recording, Stage, Tier, View, ViewerConfig,
};
use glam::Vec2;
use stadium::{Construction, Stadium};
use wasm_bindgen::JsValue;
use web_sys::console;
use web_time::Instant;

/// A paused visit still accepts input, chunks and pictures. Only invalidate
/// the layers affected by those changes. The resolved colour attachment
/// survives a presentation even when the canvas drawing buffer does not.
#[derive(Default)]
struct Refresh {
    actors: bool,
    scene: bool,
    labels: bool,
    released: bool,
    first_person: Option<u32>,
}

impl Refresh {
    /// Compare across both commands and tracking. Two players can occupy
    /// the same spot, so their clip matrices alone cannot identify the view.
    fn viewpoint(&mut self, first_person: Option<u32>) {
        if self.first_person != first_person {
            self.first_person = first_person;
            self.scene = true;
            self.labels = true;
        }
    }
}

pub(crate) struct Session {
    refresh: Refresh,
    surface: Surface,
    quality: Quality,
    stage: Stage,
    targets: Targets,
    building: Construction,
    stadium: Option<Stadium>,
    progress: Bringup,
    config: ViewerConfig,
    recording: Recording,
    requests: Requests,
    view: View,
    players: Players,
    audio: MatchAudio,
    queue: InputQueue,
    input: Input,
    captions: Captions,
    controls: Controls,
    overlay: Overlay,
    cost: FrameCost,
    started: Instant,
    diagnostics: f32,
    delta: f32,
    scale: f32,
}

impl Session {
    pub fn open(
        canvas: Canvas,
        config: ViewerConfig,
        scale: f32,
        handheld: bool,
        queue: InputQueue,
    ) -> Result<Self, JsValue> {
        MemoryBill::begin();
        let started = Instant::now();
        let footprint = Footprint::of(config.device.as_deref().or(handheld.then_some("handheld")));
        let surface = Surface::open(canvas, true)?;
        let quality = surface.quality(footprint);
        let stage = Stage::new(&quality, config.stage);
        let mut recording = Recording::new(Playback::new(config.match_time_ms));
        recording
            .loader
            .configure(footprint == Footprint::Handheld, config.readahead);
        let mut requests = Requests::new()?;
        requests.pump(&mut recording, &config, 0.);
        let building = Construction::start(&surface)?;
        let finest = Grain::of(quality.tier(), config.grain.as_deref());
        let players = Players::new(&surface, &config, finest)?;
        let view = View::new(&config);
        let captions = Captions::new(&config);
        Ok(Self {
            refresh: Refresh::default(),
            surface,
            quality,
            stage,
            targets: Targets::default(),
            building,
            stadium: None,
            progress: Bringup::default(),
            config,
            recording,
            requests,
            view,
            players,
            audio: MatchAudio::default(),
            queue,
            input: Input::default(),
            captions,
            controls: Controls::default(),
            overlay: Overlay::default(),
            cost: FrameCost::default(),
            started,
            diagnostics: 0.,
            delta: 0.,
            scale,
        })
    }

    /// Only a new presentation can be handed to the page. A paused or
    /// still-loading tick may leave the canvas drawing buffer empty.
    pub fn tick(&mut self, frame_ms: f64) -> Result<bool, JsValue> {
        let now = Instant::now();
        let elapsed = Elapsed::from_seconds(self.cost.begin(now, frame_ms));
        self.delta = elapsed.step as f32;
        if self.surface.gl.is_context_lost() {
            return Err("match viewer lost its graphics context".into());
        }
        self.input.drain(&self.queue);
        let interacted = !self.input.events.is_empty();
        self.refresh.labels = self.refresh.released || interacted;
        self.refresh.released = interacted;
        self.refresh.scene = !self.progress.ready();
        self.resize(now)?;
        self.refresh.actors = self
            .requests
            .pump(&mut self.recording, &self.config, self.delta);
        MemoryBill::hold(Held::Recording, self.recording.tracks.resident_bytes());
        if self.stadium.is_none() {
            self.stadium = self.building.step(
                &self.surface,
                &mut self.quality,
                &self.config,
                &mut self.progress,
                &mut self.players,
            )?;
        }
        let start = Instant::now();
        self.update(elapsed)?;
        self.cost.updated(start);
        let drawn = self.stadium.is_some() && (self.refresh.labels || self.refresh.scene);
        if drawn {
            self.present()?;
        }
        self.cost.submitted(self.config.instrumented());
        Ok(drawn)
    }

    fn resize(&mut self, now: Instant) -> Result<(), JsValue> {
        if let Some((w, h, scale)) = self.input.size {
            self.scale = scale;
            self.surface.canvas.resize(w, h);
        }
        let gl = &self.surface.gl;
        let (w, h) = (
            gl.drawing_buffer_width() as u32,
            gl.drawing_buffer_height() as u32,
        );
        let logical = Vec2::new(w as f32, h as f32) / self.scale;
        let median = self.cost.typical_frame_ms();
        self.quality.review(now, median);
        self.refresh.scene |= self.targets.fit(
            &self.surface,
            &mut self.stage,
            &self.quality,
            self.delta,
            median,
        )?;
        let scene = self.stage.size();
        if self.view.logical != logical || self.view.aspect != scene.x as f32 / scene.y as f32 {
            self.refresh.scene = true;
            self.view.resize(logical, scene.x, scene.y);
        }
        self.overlay.begin(logical, w, h);
        Ok(())
    }

    fn present(&mut self) -> Result<(), JsValue> {
        let squad = &self.players.squad;
        self.captions.under(
            &mut self.overlay,
            &self.config,
            &self.view,
            squad,
            &mut self.recording,
            self.controls.states,
        );
        self.controls
            .layout(&mut self.overlay, &self.config, &self.captions);
        let bar = self.controls.opacity(&self.config, &self.recording);
        self.overlay.layer(bar, |canvas| {
            self.controls.draw(
                canvas,
                &self.config,
                &self.captions,
                &self.view,
                &self.recording,
            );
        });
        self.captions.over(
            &mut self.overlay,
            &self.config,
            &self.view,
            squad,
            &self.recording,
            1. - bar,
        );
        self.controls.flight_pad(&mut self.overlay);
        let stadium = self.stadium.as_mut().ok_or("unfinished ground")?;
        if !self.refresh.scene {
            return stadium.captions(&self.surface, &self.targets, &mut self.overlay);
        }
        let visible = stadium.draw(
            &self.surface,
            &self.targets,
            &self.quality,
            &self.view,
            &mut self.players,
            &mut self.overlay,
        )?;
        // getError can wait for the GPU. Validate the first presentations
        // during bring-up, then rely on the per-tick context loss check and
        // the checks at resource allocation and resize.
        if !self.progress.ready() {
            self.surface.check("presenting replay")?;
        }
        let loader = &self.recording.loader;
        let exception = loader.nothing_to_play() || self.config.squad_is_off();
        self.progress.presented(
            self.started.elapsed().as_secs_f32(),
            self.quality.footprint(),
            loader.ready,
            exception,
            visible,
        );
        Ok(())
    }

    fn diagnostic(&mut self) {
        if !self.config.instrumented() {
            return;
        }
        self.diagnostics -= self.delta;
        if self.diagnostics > 0. {
            return;
        }
        self.diagnostics = 0.25;
        self.refresh.labels = true;
        let frame = self.cost.typical_frame_ms();
        if frame > 0. {
            self.controls.fps = format!("{:.0} fps", 1000. / frame);
        }
        let tier = match self.quality.tier() {
            Tier::Multisampled => "msaa4",
            Tier::PostProcessed => "fxaa",
        };
        self.controls.cost = format!(
            "{}\n{} {} {}",
            self.cost.strip(),
            tier,
            self.stage.readout(),
            MemoryBill::strip()
        );
    }

    fn events(&mut self) {
        let Recording {
            playback,
            loader,
            tracks,
            ..
        } = &mut self.recording;
        if !loader.ready && !playback.seeked {
            return;
        }
        for event in tracks.events_at(playback.time_ms, playback.seeked) {
            let (kind, color) = if event.category == "ball" {
                ("Ball", "color: #4fc3f7")
            } else {
                ("Player", "color: #81c784")
            };
            let stamp = playback.stamp(event.timestamp as f64, &self.config.labels);
            console::log_2(
                &JsValue::from_str(&format!("%c[{stamp}] {kind}: {}", event.description)),
                &JsValue::from_str(color),
            );
        }
    }
}

impl Frame for Session {
    fn prepare(&mut self) {
        self.controls
            .layout(&mut self.overlay, &self.config, &self.captions);
    }
    fn commands(&mut self) {
        let before = self.view.clip;
        self.controls.commands(
            &self.input,
            &mut self.view,
            &self.players.squad,
            &mut self.recording,
            self.delta,
        );
        self.refresh.scene |= before != self.view.clip;
        self.refresh.actors |= self.view.lineup.on();
        self.view.hold(
            self.delta,
            &mut self.recording,
            self.progress.ready(),
            &self.players.squad,
        );
    }
    fn lineup(&self) -> bool {
        self.view.lineup.on()
    }
    fn recording(&mut self) -> &mut Recording {
        &mut self.recording
    }
    fn motion(&mut self) -> Result<(), JsValue> {
        self.refresh.actors |=
            self.players
                .take_field(&self.surface, &self.config, &self.recording, |id| {
                    self.view.lineup.wants(id)
                })?;
        self.players.pictures.start(self.progress.ready());
        self.refresh.scene |= self.players.attach(&self.surface, &self.config)?.is_some();
        let clock = &self.recording.playback;
        self.refresh.actors |= !self.progress.ready()
            || clock.seeked
            || clock.match_delta() > 0.
            || self.view.lineup.on();
        if !self.refresh.actors {
            return Ok(());
        }
        self.refresh.scene = true;
        let squad = &mut self.players.squad;
        squad.follow(&mut self.recording);
        self.view.lineup(squad);
        squad.animate(&self.recording, Some(&self.config));
        squad.pre_roll(
            &mut self.recording,
            Some(&self.config),
            self.view.lineup.on(),
        );
        squad.pose(&self.recording.playback);
        if let Some(stadium) = &mut self.stadium {
            let drawn = squad.ball.drawn.filter(|_| squad.ball.on_pitch);
            stadium.goals.follow(&self.recording, drawn)?;
        }
        self.players.contacts();
        Ok(())
    }
    fn view(&mut self) {
        let clip = self.view.clip;
        let ring = self.view.ring;
        let dip = self.view.dip;
        self.view
            .frame(self.delta, &self.recording, &self.players.squad);
        self.refresh.viewpoint(self.view.subject.first_person());
        self.refresh.labels |= dip != self.view.dip;
        self.refresh.scene |= clip != self.view.clip || ring != self.view.ring;
        if !self.refresh.scene {
            return;
        }
        let cut = self.players.fit(
            self.view.eye(),
            self.view.forward(),
            self.view.fov,
            self.stage.size().y,
        );
        self.cost.note_cut(cut.map(|n| n as u32));
    }
    fn output(&mut self) {
        self.audio.frame(
            &mut self.recording,
            &self.players.squad.ball,
            &self.input,
            self.controls.muted,
        );
        self.events();
        self.refresh.labels |= self
            .captions
            .advance(self.delta, &self.config, &self.recording);
        self.diagnostic();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        MemoryBill::hold(Held::Recording, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::Squad;
    use glam::Vec3;

    #[test]
    fn switching_eyes_on_a_paused_frame_refreshes_visibility_once() {
        let mut squad = Squad::new([(10, false, true), (20, false, true), (30, true, false)]);
        for slot in &mut squad.players[..2] {
            slot.shown = true;
            slot.dress();
            slot.root.scale = Vec3::ONE;
            slot.pose();
        }
        let mut refresh = Refresh::default();
        let mut view = View::default();
        let replay = Recording::new(Playback::new(10000.));
        let mut previous = None;
        for (id, expected) in [
            (Some(10), vec![20]),
            (Some(20), vec![10]),
            (None, vec![10, 20]),
        ] {
            match id {
                Some(id) => view.first_person(id, &squad),
                None => view.reset(),
            }
            if id == Some(10) {
                // Both players overlap in the displayed frame.
                let at = view.project(Vec3::Y).unwrap();
                assert_eq!(view.player_at(at, &squad), Some(20));
            }
            view.frame(0.04, &replay, &squad);
            if id == Some(20) {
                assert_eq!(previous, Some(view.clip));
            }
            previous = Some(view.clip);
            refresh.viewpoint(view.subject.first_person());
            assert!(refresh.scene && refresh.labels && !refresh.actors);
            let visible = |from| {
                squad
                    .players
                    .iter()
                    .filter(|slot| slot.visible_from(from))
                    .map(|slot| slot.actor.id)
                    .collect::<Vec<_>>()
            };
            assert_eq!(visible(refresh.first_person), expected);
            assert_eq!(visible(None), [10, 20]);
            refresh.scene = false;
            refresh.labels = false;
            view.frame(0.04, &replay, &squad);
            refresh.viewpoint(view.subject.first_person());
            assert!(!refresh.scene && !refresh.labels);
            assert_eq!(previous, Some(view.clip));
            assert_eq!(squad.pose(&replay.playback), 0);
            assert!(squad.players[..2].iter().all(|slot| {
                slot.shown && slot.dressed && slot.rig.as_ref().unwrap().revision == 1
            }));
        }
    }
}
