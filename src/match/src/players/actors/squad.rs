//! The replay cast is traversed in stable slot order. All contact decisions
//! are gathered before any player is animated.

use super::pre_roll::PreRoll;
use super::*;
use crate::players::body::figure::{BodyCut, Figure};
use crate::players::body::rig::Rig;
use crate::players::kit::Outfit;
use crate::players::kit::uniforms::Uniforms;
use crate::players::portrait::Pictures;
use crate::render::asset::Handle as Asset;
use crate::render::batch::{Appearance, DrawList, Object};
use crate::render::frustum::{Bounds, Frustum};
use crate::render::geometry::Geometry;
use crate::render::lighting::Lighting;
use crate::render::program::Program;
use crate::render::shadow::{Contact as Patch, SUN};
use crate::render::surface::Surface;
use std::collections::HashMap;
use wasm_bindgen::JsValue;

pub(super) struct Sampling {
    now: f64,
    delta: f32,
    covered: bool,
    ball_position: Option<Vec3>,
    coming: Option<Contact>,
    arriving: Option<Contact>,
    cast: Cast,
}

impl Sampling {
    pub(super) fn read(recording: &mut Recording, clip_end: f64) -> Self {
        let Recording {
            playback,
            loader,
            tracks,
            ..
        } = recording;
        let now = playback.time_ms;
        // Seconds of MATCH time this frame covered. Everything derived from
        // the recording — velocity, rotation, the hold ramp — is measured
        // against this rather than against the wall clock, so it all means the
        // same thing at 1x and at 8x, and holds still while paused.
        let delta = playback.match_delta();
        // No samples here can mean two things. If the chunk covering `now` has
        // arrived, the entity really is off the pitch. If it has not, the data
        // is simply still in flight — freeze everyone where they stand rather
        // than blanking the pitch every time the viewer scrubs.
        let covered = loader.covers(now);

        let ball_position = tracks
            .ball
            .position_at(now)
            .map(|[x, y, z]| Field::to_world(x, y, z));

        // The next kick, found by walking the recording ahead of the playhead.
        // Blanked on a seek: there is no continuity to predict across one.
        let coming = if playback.seeked {
            None
        } else {
            // The ball's own track first, and the event log for the two
            // contacts it cannot show. See [`Actors::recorded_contact`].
            match Actors::next_impact(&mut tracks.ball, now) {
                Some(contact) => Some(contact),
                None => Actors::recorded_contact(&tracks.events, &mut tracks.ball, now),
            }
        };
        // …and the next arrival, likewise. See [`Actors::next_reception`].
        let arriving = if playback.seeked {
            None
        } else {
            Actors::next_reception(&mut tracks.ball, now)
        };

        let inside = |c: &Contact| now + f64::from(c.delay) * 1000. <= clip_end;
        let coming = coming.filter(inside);
        let named = coming.and_then(|contact| contact.named(&tracks.events, now));
        Self {
            now,
            delta,
            covered,
            ball_position,
            coming,
            arriving: arriving.filter(inside),
            cast: Cast {
                named,
                ..Cast::default()
            },
        }
    }

    pub(super) fn watch(
        &mut self,
        recording: &mut Recording,
        ball: &mut BallState,
        actor: &mut PlayerActor,
        root: &mut Transform,
        visible: &mut bool,
        undressed: bool,
    ) {
        Actors::watch_actor(
            &mut self.cast,
            actor,
            root,
            visible,
            undressed,
            &mut recording.tracks,
            ball,
            &recording.playback,
            self.now,
            self.delta,
            self.covered,
            self.ball_position,
            self.coming,
            self.arriving,
        );
    }

    pub(super) fn finish(self, recording: &Recording, ball: &mut BallState) {
        Actors::settle_ball(
            &recording.playback,
            ball,
            &self.cast,
            self.delta,
            self.ball_position,
            self.covered,
            self.coming,
            self.arriving,
        );
        ball.dribbler = ball.read_dribble(recording);
    }
}

pub struct PlayerSlot {
    pub actor: PlayerActor,
    keeper_step: Option<Box<PlayerActor>>,
    pub root: Transform,
    pub shown: bool,
    pub dressed: bool,
    pub carriage: Transform,
    pub rig: Option<Rig>,
}

impl PlayerSlot {
    /// Camera visibility is independent of participation in play and shadows.
    pub(crate) fn visible_from(&self, first_person: Option<u32>) -> bool {
        self.shown && first_person != Some(self.actor.id)
    }

    fn animate(&mut self, context: &Animate<'_>) {
        let player = &mut self.actor;
        if !self.shown
            || player.recorded.is_none()
            || player.at_attention.is_some()
            || context.match_delta > 1. / 15. + 1e-5
        {
            self.keeper_step = None;
            Actors::animate_tick(context, player, &mut self.root, self.shown);
            return;
        }
        let checkpoint = self
            .keeper_step
            .get_or_insert_with(|| Box::new(player.clone()));
        if context.playback.seeked
            || player.previous.is_none()
            || !player.advance_keeper(context, &mut self.root, checkpoint)
        {
            Actors::animate_tick(context, player, &mut self.root, true);
            checkpoint.as_mut().clone_from(player);
        }
    }

    pub fn dress(&mut self) {
        self.rig
            .get_or_insert_with(|| Rig::new(self.actor.is_goalkeeper));
        self.dressed = true;
    }

    pub fn pose(&mut self) -> usize {
        let Some(rig) = &mut self.rig else { return 0 };
        let (pitch, roll) = self.actor.topple();
        self.carriage = Carriage::placed(pitch, roll, self.actor.lift());
        rig.pose(
            self.root.to_matrix() * self.carriage.to_matrix(),
            &self.actor.pose,
            &self.actor.posture,
        )
    }
}

#[derive(Default)]
pub struct Squad {
    pub players: Vec<PlayerSlot>,
    pub ball: BallState,
    pub aftermath: Aftermath,
}

impl Squad {
    pub fn new(roster: impl IntoIterator<Item = (u32, bool, bool)>) -> Self {
        let players = roster
            .into_iter()
            .map(|(id, keeper, home)| {
                let width = Complexion::build(id);
                let scale = Vec3::new(width, Complexion::height(id), width);
                PlayerSlot {
                    actor: PlayerActor::new(id, keeper, home),
                    keeper_step: None,
                    root: Transform::from_scale(scale),
                    shown: false,
                    dressed: false,
                    carriage: Transform::default(),
                    rig: None,
                }
            })
            .collect();
        Self {
            players,
            ..Self::default()
        }
    }

    pub fn follow(&mut self, recording: &mut Recording) {
        let now = recording.playback.time_ms;
        let bounds = recording
            .spans
            .spans()
            .iter()
            .copied()
            .find(|&(lo, hi)| now >= lo && now <= hi)
            .unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
        let mut sample = Sampling::read(recording, bounds.1);
        for slot in &mut self.players {
            let frame = recording
                .tracks
                .keepers
                .at(slot.actor.id, sample.now, bounds.0, bounds.1);
            slot.actor.read_role(frame, recording.playback.seeked);
            if let Some(rig) = &mut slot.rig
                && rig.keeper() != slot.actor.is_goalkeeper
            {
                *rig = Rig::new(slot.actor.is_goalkeeper);
            }
            sample.watch(
                recording,
                &mut self.ball,
                &mut slot.actor,
                &mut slot.root,
                &mut slot.shown,
                !slot.dressed,
            );
        }
        sample.finish(recording, &mut self.ball);
    }

    pub fn animate(&mut self, recording: &Recording, config: Option<&ViewerConfig>) {
        if let Some(config) = config {
            self.aftermath = Aftermath::at(config, recording.playback.time_ms);
        }
        let mut siege = Siege::opened(self.ball.on_pitch.then_some(self.ball.position));
        for slot in self.players.iter().filter(|slot| slot.shown) {
            siege.observe(slot.actor.is_home, slot.root.translation);
        }
        let context = Actors::context(recording, &self.ball, &self.aftermath, siege);
        if context.is_some() {
            Contest::observe(&mut self.players, &self.ball);
        }
        let mut claims = Claims::default();
        let mut dribbler = None;
        let mut held = self.ball.cradle;
        let mut secured = None;
        for slot in &mut self.players {
            if let Some(context) = &context {
                slot.animate(context);
            }
            if !slot.shown || !self.ball.on_pitch {
                continue;
            }
            let actor = &slot.actor;
            let punt = actor.punting();
            if self.ball.held_by == Some(actor.id) && !punt {
                secured = actor.secured_ball(&slot.root);
            }
            if actor.protects_ball() && !punt {
                continue;
            }
            if let Some(claim) = actor.meeting(&slot.root, self.ball.position) {
                // A drop kick leaves this keeper's hands during his wind-up.
                if punt && self.ball.held_by == Some(actor.id) {
                    held = 0.;
                }
                claims.offer(claim);
            }
            if self.ball.dribbler == Some(actor.id) && !actor.playing_it_away() {
                dribbler = Some((actor, &slot.root));
            }
        }
        if self.ball.on_pitch {
            let ball = &mut self.ball;
            if let Some(centre) = secured {
                ball.cradle_offset = centre - ball.position;
            }
            let delta = recording.playback.match_delta();
            let previous = ball.push_offset();
            ball.dribble(dribbler, &recording.playback);
            // Roll at the speed of the visible push. Keep the recorded
            // velocity for flight, strike detection and glove contacts.
            let mut roll = ball.velocity;
            if ball.push.is_some() && ball.lead > 0.9 && delta > 0. {
                roll += (ball.push_offset() - previous) / delta;
            }
            Actors::turn_ball(ball, delta, recording.playback.seeked, roll);
            ball.drawn = Some(claims.drawn(
                ball.carried(),
                ball.led_by.map(|by| (by, Actors::ease(ball.lead))),
                held,
            ));
        }
    }

    pub fn pre_roll(
        &mut self,
        recording: &mut Recording,
        config: Option<&ViewerConfig>,
        lineup: bool,
    ) {
        PreRoll::run(recording, lineup, |recording| {
            self.follow(recording);
            self.animate(recording, config);
        });
    }

    pub fn pose(&mut self, playback: &Playback) -> usize {
        if playback.match_delta() <= 0. && !playback.seeked {
            return 0;
        }
        self.players
            .iter_mut()
            .filter(|slot| slot.shown)
            .map(PlayerSlot::pose)
            .sum()
    }
}

struct Dressed {
    keeper: bool,
    outfit: Outfit<Appearance>,
    figure: Figure,
    revision: u64,
}

/// All vectors share roster order for the lifetime of the session. A player
/// keeps his materials when he is off the field or changes detail level.
pub struct Players {
    pub patches: DrawList,
    shadows: Vec<Object>,
    disc: (Asset<Geometry>, Appearance),
    pub squad: Squad,
    pub pictures: Pictures,
    uniforms: Uniforms,
    roster: HashMap<u32, usize>,
    wearing: Vec<Option<Dressed>>,
    cuts: Vec<BodyCut>,
}

impl Players {
    pub fn new(surface: &Surface, config: &ViewerConfig, finest: Grain) -> Result<Self, JsValue> {
        let team: &[PlayerInfo] = if config.squad_is_off() {
            &[]
        } else {
            &config.players
        };
        let squad = Squad::new(team.iter().map(|p| (p.id, p.is_goalkeeper(), p.is_home)));
        let roster = team.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
        let wearing = team.iter().map(|_| None).collect();
        Ok(Self {
            squad,
            roster,
            wearing,
            patches: DrawList::default(),
            shadows: Vec::new(),
            disc: Patch::patch(surface)?,
            cuts: vec![BodyCut::upload(surface, finest)?],
            uniforms: Uniforms::new(surface, config)?,
            pictures: Pictures::new()?,
        })
    }

    pub fn cut_next(&mut self, surface: &Surface) -> Result<bool, JsValue> {
        let Some(&next) = self.cuts[0].grain.and_coarser().get(self.cuts.len()) else {
            return Ok(false);
        };
        self.cuts.push(BodyCut::upload(surface, next)?);
        Ok(true)
    }

    pub fn dress(&mut self, surface: &Surface, player: &PlayerInfo) -> Result<(), JsValue> {
        let index = *self.roster.get(&player.id).ok_or("missing roster slot")?;
        if self.wearing[index].is_some() {
            return Ok(());
        }
        let slot = &mut self.squad.players[index];
        let outfit = self.uniforms.outfit(surface, player)?;
        slot.dress();
        let rig = slot.rig.as_ref().unwrap();
        let figure = Figure::dress(&self.cuts[0], rig, &outfit);
        self.wearing[index] = Some(Dressed {
            keeper: rig.keeper(),
            outfit,
            figure,
            revision: rig.revision,
        });
        self.pictures.request(player);
        Ok(())
    }

    pub fn take_field(
        &mut self,
        surface: &Surface,
        config: &ViewerConfig,
        recording: &Recording,
        lineup: impl Fn(u32) -> bool,
    ) -> Result<bool, JsValue> {
        let mut dressed = false;
        let clock = &recording.playback;
        let horizon = clock.time_ms + f64::from(Actors::DRESSING_LEAD * clock.speed.max(0.1));
        let mut budget = if clock.seeked {
            usize::MAX
        } else {
            Actors::DRESSING_ROOM
        };
        for index in 0..self.wearing.len() {
            if budget == 0 {
                break;
            }
            if self.wearing[index].is_some() {
                continue;
            }
            let player = &config.players[index];
            let opens = recording
                .tracks
                .players
                .get(&player.id)
                .and_then(Track::opens_at);
            if lineup(player.id) || opens.is_some_and(|t| t <= horizon) {
                self.dress(surface, player)?;
                budget -= 1;
                dressed = true;
            }
        }
        Ok(dressed)
    }

    /// Take at most one decoded face. The new draw list takes ownership
    /// immediately so no batch retains a superseded texture.
    pub fn attach(
        &mut self,
        surface: &Surface,
        config: &ViewerConfig,
    ) -> Result<Option<u32>, JsValue> {
        let Some((id, picture)) = self.pictures.take() else {
            return Ok(None);
        };
        let Some(&index) = self.roster.get(&id) else {
            return Ok(None);
        };
        let Some(dressed) = &mut self.wearing[index] else {
            return Ok(None);
        };
        let player = &config.players[index];
        if player.id != id {
            return Ok(None);
        }
        let finest = self.cuts[0].grain;
        let rig = self.squad.players[index].rig.as_ref().unwrap();
        self.uniforms
            .replace(surface, player, &mut dressed.outfit, &picture, finest)?;
        let cut = &self.cuts[dressed.figure.grain.rank() - finest.rank()];
        dressed.figure = Figure::dress(cut, rig, &dressed.outfit);
        dressed.revision = rig.revision;
        Ok(Some(id))
    }

    pub fn details(&self) -> impl Iterator<Item = (u32, Grain)> + '_ {
        self.squad
            .players
            .iter()
            .zip(&self.wearing)
            .filter_map(|(slot, dressed)| {
                let dressed = dressed.as_ref()?;
                slot.shown.then_some((slot.actor.id, dressed.figure.grain))
            })
    }

    pub fn fit(&mut self, eye: Vec3, forward: Vec3, fov: f32, rows: u32) -> [usize; 3] {
        let mut count = [0; 3];
        let finest = self.cuts[0].grain;
        for (slot, dressed) in self.squad.players.iter().zip(&mut self.wearing) {
            if !slot.shown {
                continue;
            }
            let Some(dressed) = dressed else { continue };
            let rig = slot.rig.as_ref().unwrap();
            let pixels = Grain::projected(
                eye,
                forward,
                fov,
                rows,
                slot.root.translation,
                slot.root.scale.y,
            );
            let wanted = dressed.figure.grain.at_height(pixels, finest);
            let cut = &self.cuts[wanted.available(finest, self.cuts.len())];
            count[cut.grain.rank()] += 1;
            if dressed.figure.grain != cut.grain || dressed.keeper != rig.keeper() {
                dressed.keeper = rig.keeper();
                dressed.figure = Figure::dress(cut, rig, &dressed.outfit);
                dressed.revision = rig.revision;
            }
        }
        count
    }

    fn visible(
        &mut self,
        first_person: Option<u32>,
        include: impl Fn(Bounds) -> bool,
        mut draw: impl FnMut(&mut Figure) -> Result<(), JsValue>,
    ) -> Result<usize, JsValue> {
        let mut count = 0;
        for (slot, wearing) in self.squad.players.iter().zip(&mut self.wearing) {
            if !slot.visible_from(first_person) {
                continue;
            }
            let Some(dressed) = wearing else { continue };
            // Readiness counts dressed participants even if the opening
            // camera is looking at an empty part of the pitch.
            count += 1;
            let rig = slot.rig.as_ref().unwrap();
            // Follow the posed skeleton through dives and jumps. Leave
            // room beyond joint centres for the head, boots and clothing.
            let joints = rig.bones.iter().map(|bone| bone.world.w_axis.truncate());
            if !include(Bounds::around(joints, 0.65 * slot.root.scale.max_element())) {
                continue;
            }
            if dressed.keeper != rig.keeper() {
                let cut = &self.cuts[dressed.figure.grain.rank() - self.cuts[0].grain.rank()];
                dressed.figure = Figure::dress(cut, rig, &dressed.outfit);
                dressed.keeper = rig.keeper();
                dressed.revision = rig.revision;
            }
            if dressed.revision != rig.revision {
                dressed.figure.update(rig);
                dressed.revision = rig.revision;
            }
            draw(&mut dressed.figure)?;
        }
        Ok(count)
    }

    pub fn contacts(&mut self) {
        let shown = self.squad.players.iter().filter(|p| p.shown && p.dressed);
        if self.shadows.len() != shown.clone().count() {
            self.patches = DrawList::default();
            self.shadows.clear();
        }
        for (index, slot) in shown.enumerate() {
            let model = Patch::player(
                slot.root.translation,
                Physique::STATURE * slot.root.scale.y,
                slot.actor.lift(),
            )
            .matrix();
            if let Some(&object) = self.shadows.get(index) {
                self.patches.set(object, model, [1.; 4]);
            } else {
                self.shadows.push(self.patches.patch(
                    self.disc.0.clone(),
                    self.disc.1.clone(),
                    model,
                ));
            }
        }
    }

    pub fn shadow(
        &mut self,
        surface: &Surface,
        program: &Program,
        lineup: bool,
        camera: &Frustum,
    ) -> Result<usize, JsValue> {
        self.visible(
            None,
            |bounds| camera.intersects(Self::shadow_bounds(bounds)),
            |figure| figure.shadow(surface, program, lineup),
        )
    }

    // An off-camera player can cast onto visible turf or another player.
    // Sweep the entire figure along the sunlight past the apron, allowing
    // for the shadow filter at the edge of the frame.
    fn shadow_bounds(body: Bounds) -> Bounds {
        let cast = SUN * ((body.max.y + 0.1).max(0.) / -SUN.y);
        Bounds::around(
            [body.min, body.max, body.min + cast, body.max + cast].into_iter(),
            0.3,
        )
    }

    pub fn draw(
        &mut self,
        surface: &Surface,
        light: &Lighting,
        samples: u32,
        lineup: bool,
        first_person: Option<u32>,
        camera: &Frustum,
    ) -> Result<usize, JsValue> {
        self.visible(
            first_person,
            |bounds| camera.intersects(bounds),
            |figure| figure.draw(surface, light, samples, lineup),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;

    #[test]
    fn a_hidden_caster_can_still_shadow_the_visible_pitch() {
        let camera = Frustum::new(Mat4::IDENTITY);
        let player = |x| Bounds::around([Vec3::new(x, 1., 0.)].into_iter(), 0.7);
        assert!(!camera.intersects(player(2.)));
        assert!(camera.intersects(Players::shadow_bounds(player(2.))));
        assert!(!camera.intersects(Players::shadow_bounds(player(6.))));
        assert!(!camera.intersects(Players::shadow_bounds(player(-3.))));
    }

    #[test]
    fn hidden_or_unchanged_players_do_not_rewrite_a_pose() {
        let mut squad = Squad::new([(10, false, true), (20, true, false)]);
        for slot in &mut squad.players {
            slot.dress();
        }
        let mut clock = Playback::new(120_000.);
        clock.seeked = true;
        squad.players[0].shown = true;
        assert_eq!(squad.pose(&clock), 15);
        assert_eq!(squad.players[1].rig.as_ref().unwrap().revision, 0);
        assert_eq!(squad.pose(&clock), 0);
        squad.players[1].shown = true;
        assert_eq!(squad.pose(&clock), 35);
        clock.end_frame();
        for _ in 0..120 {
            assert_eq!(squad.pose(&clock), 0);
        }
        assert!(
            squad
                .players
                .iter()
                .all(|slot| slot.rig.as_ref().unwrap().revision == 1)
        );
        clock.advanced_ms = 1000. / 60.;
        squad.players[0].root.translation.x += 1.;
        assert_eq!(squad.pose(&clock), 15);
        assert_eq!(squad.players[1].rig.as_ref().unwrap().revision, 1);
    }
}
