//! One lens for the scene, labels and pointer hits. Only the aspect comes
//! from the drawing buffer. Input and overlays stay in CSS pixels.
use super::{
    CameraFlight, CameraOrbit, CameraRig, CameraSubject, CameraZoom, ChangeoverShot, GoalShot,
    Lineup, Transform, TvCamera,
};
use crate::app::config::ViewerConfig;
use crate::broadcast::cut::CutFade;
use crate::broadcast::focus::FocusRing;
use crate::players::actors::squad::Squad;
use crate::recording::loader::Recording;
use glam::{Mat4, Vec2, Vec3, camera::rh::proj::opengl::perspective};
use std::collections::BTreeSet;

pub struct View {
    pub zoom: CameraZoom,
    pub orbit: CameraOrbit,
    pub flight: CameraFlight,
    pub subject: CameraSubject,
    pub goal: GoalShot,
    pub changeover: ChangeoverShot,
    pub lineup: Lineup,
    pub pose: Transform,
    pub fov: f32,
    pub clip: Mat4,
    pub logical: Vec2,
    pub aspect: f32,
    pub ring: Option<Mat4>,
    pub dip: f32,
    breath: f32,
    fade: CutFade,
    pub(super) rig: TvCamera,
}
impl Default for View {
    fn default() -> Self {
        let mut view = Self {
            zoom: CameraZoom::default(),
            orbit: CameraOrbit::default(),
            flight: CameraFlight::default(),
            subject: CameraSubject::default(),
            goal: GoalShot::default(),
            changeover: ChangeoverShot::default(),
            lineup: Lineup::default(),
            pose: Transform::from_xyz(0., TvCamera::HEIGHT, -TvCamera::rest_reach())
                .looking_at(Vec3::ZERO, Vec3::Y),
            fov: TvCamera::FOV,
            clip: Mat4::IDENTITY,
            logical: Vec2::ONE,
            aspect: 1.,
            ring: None,
            dip: 0.,
            breath: 0.,
            fade: CutFade::default(),
            rig: TvCamera { focus: Vec3::ZERO },
        };
        view.rebuild();
        view
    }
}
impl View {
    pub fn new(config: &ViewerConfig) -> Self {
        Self {
            lineup: Lineup::new(config),
            changeover: ChangeoverShot::new(config),
            ..Self::default()
        }
    }
    fn hands_off(&self) -> bool {
        self.flight.airborne() || self.subject.locked() || self.orbit.bearing.abs() > 1e-3
    }
    /// Run before sampling so a skip or a return to the opening clip also
    /// moves the playhead for the current picture.
    pub fn hold(&mut self, delta: f32, recording: &mut Recording, ready: bool, squad: &Squad) {
        self.lineup
            .advance(delta, recording, ready, self.hands_off(), |id| {
                squad.players.iter().any(|p| p.actor.id == id && p.dressed)
            });
    }
    pub fn lineup(&self, squad: &mut Squad) {
        self.lineup.arrange(squad);
    }

    /// Once the poses are known the touchline shot can see the final headings.
    pub fn frame(&mut self, delta: f32, recording: &Recording, squad: &Squad) {
        let playback = &recording.playback;
        self.track(delta, squad);
        let visible = squad.players.iter().filter(|p| p.shown);
        self.changeover.watch(
            delta,
            playback.time_ms,
            self.hands_off(),
            visible.clone().map(|p| (p.actor.id, &p.root)),
        );
        let hands_off = self.flight.airborne() || self.subject.locked() || self.lineup.on();
        self.goal.watch(
            delta,
            playback.seeked,
            &squad.aftermath,
            hands_off,
            visible.map(|p| (&p.actor, &p.root)),
        );
        self.follow(delta, playback.seeked, squad);
        self.ring = self
            .subject
            .target()
            .map(|at| FocusRing::matrix(&mut self.breath, delta, &self.subject, at));
        self.dip = self
            .fade
            .advance(playback.cut, playback.speed, delta)
            .unwrap_or_default();
    }

    pub fn resize(&mut self, logical: Vec2, width: u32, height: u32) {
        self.logical = logical.max(Vec2::ONE);
        self.aspect = width.max(1) as f32 / height.max(1) as f32;
        self.rebuild();
    }
    fn rebuild(&mut self) {
        let near = if self.subject.first_person().is_some() {
            0.08
        } else {
            0.24
        };
        self.clip =
            perspective(self.fov, self.aspect, near, 1000.) * self.pose.to_matrix().inverse();
    }
    pub fn eye(&self) -> Vec3 {
        self.pose.translation
    }
    pub fn forward(&self) -> Vec3 {
        self.pose.rotation * Vec3::NEG_Z
    }
    pub fn project(&self, point: Vec3) -> Option<Vec2> {
        let clip = self.clip * point.extend(1.);
        if clip.w <= 0. || clip.z.abs() > clip.w {
            return None;
        }
        let ndc = clip.truncate() / clip.w;
        Some(Vec2::new(1. + ndc.x, 1. - ndc.y) * 0.5 * self.logical)
    }
    pub fn player_at(&self, at: Vec2, squad: &Squad) -> Option<u32> {
        let first_person = self.subject.first_person();
        let players = squad
            .players
            .iter()
            .filter(|p| p.visible_from(first_person))
            .map(|p| (p.actor.id, p.root.translation, p.root.scale.y));
        CameraSubject::nearest(at, self.eye(), players, |point| self.project(point))
    }
    pub fn pick(&mut self, at: Vec2, squad: &Squad) {
        let hit = self.player_at(at, squad);
        self.subject.pick(hit, &mut self.flight);
    }
    pub fn first_person(&mut self, id: u32, squad: &Squad) {
        if squad.players.iter().any(|p| p.shown && p.actor.id == id) {
            self.subject.enter(id, &mut self.flight);
        }
    }
    pub fn track(&mut self, delta: f32, squad: &Squad) {
        self.subject.track(delta, |id| {
            squad
                .players
                .iter()
                .find(|p| p.shown && p.actor.id == id)
                .map(|p| p.root.translation)
        });
    }
    pub fn follow(&mut self, delta: f32, seeked: bool, squad: &Squad) {
        let eyes = self.subject.first_person().and_then(|id| {
            let pose = Self::eyes(squad, id);
            if pose.is_none() {
                self.subject.release();
            }
            pose
        });
        if let Some(pose) = TvCamera::frame(self, &squad.ball, seeked, delta, eyes) {
            self.pose = pose;
        }
        self.rebuild();
    }

    fn eyes(squad: &Squad, id: u32) -> Option<Transform> {
        let player = squad.players.iter().find(|p| p.shown && p.actor.id == id)?;
        let (position, gaze) = player.rig.as_ref()?.gaze()?;
        let eye = CameraFlight::bounded(position);
        // A diving keeper can roll onto his side. Rebuild the horizon from
        // world up and use the body heading when the face points straight down.
        let direction = if gaze.y.abs() > CameraFlight::TILT.sin() {
            let facing = player.root.rotation * Vec3::Z;
            let horizontal = Vec3::new(facing.x, 0., facing.z).normalize_or(Vec3::Z);
            horizontal * CameraFlight::TILT.cos()
                + Vec3::Y * CameraFlight::TILT.sin().copysign(gaze.y)
        } else {
            gaze
        };
        Some(Transform::from_translation(eye).looking_at(eye + direction, Vec3::Y))
    }
    pub fn drag(&mut self, delta: Vec2) {
        if delta != Vec2::ZERO {
            self.subject.release();
            self.orbit.drag(delta, &mut self.flight);
        }
    }
    pub fn steer(&mut self, keys: &BTreeSet<String>, drive: Vec3, boost: bool, delta: f32) {
        let axis = |plus: &[&str], minus: &[&str]| {
            f32::from(plus.iter().any(|key| keys.contains(*key)))
                - f32::from(minus.iter().any(|key| keys.contains(*key)))
        };
        let push = Vec3::new(
            axis(&["KeyD", "ArrowRight"], &["KeyA", "ArrowLeft"]),
            axis(&["KeyE"], &["KeyQ"]),
            axis(&["KeyW", "ArrowUp"], &["KeyS", "ArrowDown"]),
        );
        self.flight.fly(
            &mut self.pose,
            push + drive,
            boost || keys.contains("ShiftLeft") || keys.contains("ShiftRight"),
            delta,
        );
        if self.flight.airborne() {
            self.subject.release();
            self.rebuild();
        }
    }
    pub fn wheel(&mut self, y: f32, pixels: bool) {
        self.zoom.turn(if pixels {
            y / CameraZoom::PIXELS_PER_NOTCH
        } else {
            y
        });
    }
    pub fn reset(&mut self) {
        CameraRig::reset(
            &mut self.orbit,
            &mut self.zoom,
            &mut self.flight,
            &mut self.subject,
        );
    }
    pub fn moved(&self) -> bool {
        CameraRig::moved(&self.orbit, &self.zoom, &self.flight, &self.subject)
    }
}

#[cfg(test)]
mod tests;
