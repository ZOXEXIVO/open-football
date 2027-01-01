use super::{Footprint, Gl, Held, Link, Program, Stage, Surface, Targets, Vec3, WebGlReview};
use glam::Quat;
use glam::camera::rh::{proj::opengl::perspective, view::look_at_mat4};
use match_viewer::render::Aftermath;
use match_viewer::render::frustum::Frustum;
use match_viewer::render::lighting::Lighting;
use match_viewer::render::shadow::Shadow;
use match_viewer::render::{Dome, Ground, Terraces, VenueInfo};
use match_viewer::render::{Football, Goals};
use match_viewer::render::{Gait, Grain, MemoryBill, Players, Tier, ViewerConfig};
use serde_json::{from_str, json};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Stadium {
    surface: Surface,
    targets: Targets,
    pending: Vec<Link>,
    daylight: Option<Lighting>,
    caster: Option<Program>,
    compose: Option<Program>,
    shadow: Option<Shadow>,
    sample_count: u32,
    ground: Ground,
    stands: Option<(Dome, Terraces)>,
    goals: Option<(Goals, Football)>,
    players: Option<(Players, ViewerConfig)>,
}

#[wasm_bindgen]
impl Stadium {
    #[wasm_bindgen(constructor)]
    pub fn new(
        target: JsValue,
        json: &str,
        fxaa: bool,
        crowd: Option<String>,
        net: bool,
    ) -> Result<Self, JsValue> {
        let surface = WebGlReview::new(target, true)?.surface;
        let mut quality = surface.quality(Footprint::Roomy);
        if fxaa {
            quality.confirm_device("Intel(R) UHD Graphics 620");
        }
        let mut stage = Stage::new(&quality, None);
        let mut targets = Targets::default();
        targets.fit(&surface, &mut stage, &quality, 0., 0.)?;
        let mut shadow = None;
        Shadow::fit(&mut shadow, &surface, quality.tier(), surface.limit)?;
        let pending = [Targets::COMPOSE, Shadow::SOURCE, Lighting::SOURCE]
            .into_iter()
            .map(|source| Link::start(&surface, source))
            .collect::<Result<Vec<_>, _>>()?;
        let venue: VenueInfo = from_str(json).map_err(|e| JsValue::from(e.to_string()))?;
        let mut ground = Ground::turf(&surface, &venue, quality.tier())?;
        ground.surround(&surface)?;
        ground.lines(&surface)?;
        ground.boards(&surface)?;
        let stands = if let Some(crowd) = crowd {
            Some((
                Dome::new(&surface)?,
                Terraces::new(
                    &surface,
                    &venue,
                    [
                        [19., 103., 170.],
                        [229., 233., 241.],
                        [237., 69., 43.],
                        [255., 227., 62.],
                    ]
                    .map(|rgb| Vec3::from_array(rgb) / 255.),
                    &quality,
                    Some(&crowd),
                )?,
            ))
        } else {
            None
        };
        let goals = if net {
            Some((Goals::new(&surface)?, Football::new(&surface)?))
        } else {
            None
        };
        Ok(Self {
            goals,
            players: None,
            stands,
            surface,
            targets,
            pending,
            shadow,
            sample_count: quality.samples(),
            ground,
            daylight: None,
            caster: None,
            compose: None,
        })
    }

    pub fn players(&mut self, json: &str) -> Result<(), JsValue> {
        let config: ViewerConfig = from_str(json).map_err(|e| JsValue::from(e.to_string()))?;
        let grain = Grain::of(Tier::Multisampled, config.grain.as_deref());
        let mut cast = Players::new(&self.surface, &config, grain)?;
        for (i, player) in config.players.iter().enumerate() {
            cast.dress(&self.surface, player)?;
            let slot = &mut cast.squad.players[i];
            slot.shown = true;
            slot.root.translation.x = i as f32 * 4.;
            if player.is_goalkeeper() {
                slot.root.translation += Vec3::new(0.39, 0.83, 0.);
                slot.root.rotation = Quat::from_rotation_z(1.13);
            }
        }
        self.players = Some((cast, config));
        Ok(())
    }

    pub fn portraits(&mut self, ready: bool, attach: bool) -> Result<String, JsValue> {
        let (cast, config) = self.players.as_mut().ok_or("no cast")?;
        let start = cast.pictures.start(ready);
        let owner = if attach {
            cast.attach(&self.surface, config)?
        } else {
            None
        };
        let counts = cast.pictures.counts();
        Ok(json!({"start":start,"owner":owner,"counts":counts,"bytes":MemoryBill::of(Held::Faces)}).to_string())
    }

    pub fn remove_players(&mut self) -> usize {
        self.players = None;
        MemoryBill::of(Held::Faces)
    }

    pub fn detail(&mut self, depth: f32) -> Result<String, JsValue> {
        let (cast, _) = self.players.as_mut().ok_or("no squad")?;
        if depth == 0. {
            cast.cut_next(&self.surface)?;
        }
        let count = cast.fit(Vec3::Z * depth, Vec3::NEG_Z, 0.84, 720);
        Ok(json!(count).to_string())
    }

    pub fn draw(&mut self, shot: u32) -> Result<bool, JsValue> {
        if let Some((_, banks)) = &mut self.stands
            && banks.remaining() > 0
        {
            banks.raise(&self.surface)?;
            return Ok(false);
        }
        if !self.linked()? {
            return Ok(false);
        }
        let (eye, target, up) = Self::camera(shot);
        if let Some((goals, football)) = &mut self.goals {
            Self::motion(shot, goals, football)?;
        }
        if let Some((players, _)) = &mut self.players {
            for slot in &mut players.squad.players {
                let rig = slot.rig.as_mut().unwrap();
                rig.place(slot.root.to_matrix(), &Self::stance(rig.keeper(), shot));
            }
        }
        let surface = &self.surface;
        let gl = &surface.gl;
        let aspect = gl.drawing_buffer_width() as f32 / gl.drawing_buffer_height() as f32;
        let projection = perspective(0.84, aspect, 0.24, 1000.) * look_at_mat4(eye, target, up);
        let camera = Frustum::new(projection);
        if let Some(shadow) = &self.shadow {
            let caster = self.caster.as_ref().ok_or("missing depth program")?;
            shadow.begin(gl, caster)?;
            if let Some((figure, _)) = &mut self.players {
                figure.shadow(surface, caster, false, &camera)?;
            }
            if let Some((goals, ball)) = &mut self.goals {
                Shadow::draw(surface, caster, &mut goals.frames, Held::Ground)?;
                Shadow::draw(surface, caster, &mut ball.draws, Held::Ground)?;
            }
            Shadow::draw(surface, caster, &mut self.ground.draws, Held::Ground)?;
            if let Some((_, banks)) = &mut self.stands {
                for bank in banks.visible(eye) {
                    Shadow::draw(surface, caster, bank, Held::Ground)?;
                }
            }
        }
        gl.clear_color(0.024, 0.025, 0.029, 1.);
        let size = self.targets.begin()?;
        let daylight = self.daylight.as_ref().ok_or("missing daylight")?;
        daylight.begin(surface, size, projection, eye, self.shadow.as_ref())?;
        self.ground.draw(surface, eye, |m| {
            daylight.material(gl, m, self.sample_count)
        })?;
        if let Some((figure, _)) = &mut self.players {
            figure.draw(surface, daylight, self.sample_count, false, None, &camera)?;
        }
        if let Some((dome, banks)) = &mut self.stands {
            for bank in banks.visible(eye) {
                bank.draw(surface, Held::Ground, |m| {
                    daylight.material(gl, m, self.sample_count)
                })?;
            }
            let ms = match shot {
                10 => 355.,
                11 => 985.,
                12 | 13 | 16 => 1850.,
                14 => 4820.,
                _ => -1.,
            };
            let writes = banks.react(&Aftermath::goal(shot != 16, ms))?;
            if shot == 13 && writes > 0 {
                return Err("PAUSE changed spectator geometry".into());
            }
            for crowd in banks.spectators(eye, &camera) {
                crowd.draw(surface, Held::Crowd, |m| {
                    daylight.material(gl, m, self.sample_count)
                })?;
            }
            dome.follow(eye);
            dome.draws.draw(surface, Held::Ground, |m| {
                daylight.material(gl, m, self.sample_count)
            })?;
        }
        if let Some((goals, ball)) = &mut self.goals {
            for draws in [
                &mut goals.frames,
                &mut ball.draws,
                &mut ball.patch,
                &mut goals.cords,
            ] {
                draws.draw(surface, Held::Ground, |m| {
                    daylight.material(gl, m, self.sample_count)
                })?;
            }
        }
        surface.check("stadium")?;
        self.targets
            .compose(self.compose.as_ref().ok_or("missing composition")?)?;
        gl.disable(Gl::DEPTH_TEST);
        surface.check("presentation")?;
        Ok(true)
    }
}

impl Stadium {
    fn linked(&mut self) -> Result<bool, JsValue> {
        while let Some(link) = self.pending.last_mut() {
            let Some(program) = link.poll()? else {
                return Ok(false);
            };
            self.pending.pop();
            match self.pending.len() {
                2 => self.daylight = Some(Lighting::new(&self.surface, program)?),
                1 => self.caster = Some(program),
                _ => self.compose = Some(program),
            }
        }
        Ok(true)
    }

    fn stance(keeper: bool, shot: u32) -> Gait {
        let phase = ((shot - 200) % 6) as f32 * 0.62;
        let mut gait = Gait::resting();
        if keeper {
            gait.dive = 1.;
            gait.stretch = 0.42 + phase * 0.18;
            gait.lead = -1.;
            gait.reach = 0.84;
        } else {
            gait.run = 0.89;
            gait.phase = phase;
            gait.cadence = 0.78;
            gait.swing = phase - 1.6;
            gait.power = 0.8;
            gait.foot = 1.;
        }
        gait
    }
    fn lens(shot: u32) -> (Vec3, Vec3, Vec3) {
        let index = (shot - 200) / 6;
        let pose = (shot - 200) % 6;
        let x = index as f32 * 4.;
        let keeper = index.is_multiple_of(2);
        let y = if keeper { 1.28 } else { 1.32 };
        let z = if pose.is_multiple_of(2) { 1.33 } else { -1.23 };
        let wide = if pose < 2 { 2.1 } else { 1. };
        let offset = if keeper { 0.5 } else { 0. };
        (
            Vec3::new(x - offset + 0.22, y + 0.17, z * wide),
            Vec3::new(x - offset, y, 0.),
            Vec3::Y,
        )
    }

    fn camera(shot: u32) -> (Vec3, Vec3, Vec3) {
        match shot {
            0 => (Vec3::new(0., 95., 0.), Vec3::ZERO, Vec3::NEG_Z),
            1 => (Vec3::new(9., 3.8, 11.), Vec3::new(0., 0., 9.), Vec3::Y),
            2 => (Vec3::new(10., 2.4, 28.), Vec3::new(-5., 1., 37.4), Vec3::Y),
            // Across the halfway line, close enough to resolve individual leaves.
            3 => (Vec3::new(0.37, 0.37, 4.7), Vec3::new(0., 0., 4.), Vec3::Y),
            4 => (Vec3::new(0., 4., 30.), Vec3::new(0., 7., 50.), Vec3::Y),
            5 => (Vec3::new(58., 9., 39.), Vec3::new(56., 10., 46.), Vec3::Y),
            6 => (Vec3::new(75., 3., 48.), Vec3::ZERO, Vec3::Y),
            7 => (Vec3::new(0., 45., 89.), Vec3::new(0., 8., 0.), Vec3::Y),
            8 => (Vec3::new(0., 3.5, 4.), Vec3::new(3., 6., -10.), Vec3::Y),
            9..=15 => (Vec3::new(54., 3.5, 0.), Vec3::new(65., 4.5, 0.), Vec3::Y),
            16 => (Vec3::new(-54., 3.5, 0.), Vec3::new(-65., 4.5, 0.), Vec3::Y),
            20..=92 => {
                let t = (shot - 20) as f32 / 72.;
                let (s, c) = (t * 2.7).sin_cos();
                (
                    Vec3::new(s * 74., 3. + t * 62., c * 57.),
                    Vec3::new(0., 6., 0.),
                    Vec3::Y,
                )
            }
            200.. => Self::lens(shot),
            100..=199 => (
                Vec3::new(57.6, 1.22, -1.7),
                Vec3::new(53., 1.05, 0.2),
                Vec3::Y,
            ),
            _ => (Vec3::new(0., 25., 48.), Vec3::ZERO, Vec3::Y),
        }
    }
    fn motion(shot: u32, goals: &mut Goals, football: &mut Football) -> Result<(), JsValue> {
        let frame = shot.saturating_sub(100);
        let sample = |i: u32| {
            let t = i as f32;
            let x = if i < 14 {
                50.55 + 0.32 * t
            } else {
                54.90 - (t - 14.).min(37.) * 0.075
            };
            let point = Vec3::new(x, (0.68 - t * 0.015).max(0.), 0.35 - t * 0.007);
            (f64::from(i) * 1000. / 60., point)
        };
        let position = sample(frame).1;
        football.place(position, Quat::from_rotation_z(frame as f32 * -0.56));
        goals.ripple(Some(position), (0..=frame).map(sample))?;
        Ok(())
    }
}
