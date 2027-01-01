use crate::app::bill::MemoryBill;
use crate::app::bringup::Bringup;
use crate::app::config::Rgba;
use crate::art::textures::{Blades, Textures};
use crate::render::frustum::Frustum;
use crate::render::lighting::Lighting;
use crate::render::material::Material;
use crate::render::overlay::{Overlay, Quads};
use crate::render::program::{Link, Program, Source};
use crate::render::shadow::Shadow;
use crate::render::surface::Surface;
use crate::render::target::Targets;
use crate::render::upload::Map;
use crate::render::{
    Dome, Football, Goals, Ground, Held, Players, Quality, Ring, Terraces, View, ViewerConfig,
};
use glam::Vec3;
use wasm_bindgen::JsValue;
use web_time::Instant;

#[derive(Default)]
pub(super) struct Construction {
    links: Vec<Link>,
    pending: usize,
    grass: Option<Blades>,
    daylight: Option<Lighting>,
    caster: Option<Program>,
    compose: Option<Program>,
    captions: Option<Program>,
    shadow: Option<Shadow>,
    ground: Option<Ground>,
    dome: Option<Dome>,
    terraces: Option<Terraces>,
    goals: Option<Goals>,
    ball: Option<Football>,
    ring: Option<Ring>,
}

impl Construction {
    const SOURCES: [Source<'static>; 4] = [
        Targets::COMPOSE,
        Quads::SOURCE,
        Shadow::SOURCE,
        Lighting::SOURCE,
    ];

    pub fn start(surface: &Surface) -> Result<Self, JsValue> {
        let mut build = Self {
            pending: Self::SOURCES.len(),
            ..Self::default()
        };
        if surface.parallel {
            for source in Self::SOURCES {
                build.links.push(Link::start(surface, source)?);
            }
        }
        Ok(build)
    }

    fn poll(&mut self, surface: &Surface, report: bool) -> Result<(), JsValue> {
        // Only one potentially blocking link per animation callback.
        if !surface.parallel && self.pending > 0 && self.links.is_empty() {
            let source = Self::SOURCES[self.pending - 1];
            self.links.push(Link::start(surface, source)?);
        }
        while let Some(link) = self.links.last_mut() {
            let Some(program) = link.poll()? else {
                break;
            };
            if report {
                MemoryBill::announce(&link.report());
            }
            self.links.pop();
            self.pending -= 1;
            match self.pending {
                3 => self.daylight = Some(Lighting::new(surface, program)?),
                2 => self.caster = Some(program),
                1 => self.captions = Some(program),
                _ => self.compose = Some(program),
            }
        }
        Ok(())
    }

    fn teams(config: &ViewerConfig) -> [Vec3; 4] {
        let white = Rgba([255; 4]);
        [
            config.home.background_color(Rgba([26, 41, 87, 255])),
            config.home.foreground_color(white),
            config.away.background_color(Rgba([179, 64, 0, 255])),
            config.away.foreground_color(white),
        ]
        .map(|Rgba([r, g, b, _])| Vec3::new(r as f32, g as f32, b as f32) / 255.)
    }

    /// The four large banks alternate with smaller uploads. At most one
    /// bank or coarser figure is constructed in any animation frame.
    pub fn step(
        &mut self,
        surface: &Surface,
        quality: &mut Quality,
        config: &ViewerConfig,
        progress: &mut Bringup,
        players: &mut Players,
    ) -> Result<Option<Stadium>, JsValue> {
        self.poll(surface, config.instrumented())?;
        if let Some(course) = progress.next(quality.footprint()) {
            match course {
                1 => {
                    let start = Instant::now();
                    let grass = self.grass.get_or_insert_with(Textures::seed);
                    while !Textures::grow(grass) {
                        if start.elapsed().as_millis() >= 10 {
                            return Ok(None);
                        }
                    }
                    let strokes = self.grass.take().ok_or("unfinished turf")?;
                    self.ground = Some(Ground::prepared(
                        surface,
                        &config.venue,
                        quality.tier(),
                        |shade| Textures::harvest(strokes, shade),
                    )?);
                }
                2 => self
                    .ground
                    .as_mut()
                    .ok_or("missing turf")?
                    .surround(surface)?,
                3 => self.ground.as_mut().ok_or("missing turf")?.lines(surface)?,
                4 => self.goals = Some(Goals::new(surface)?),
                5 => {
                    self.terraces = Some(Terraces::new(
                        surface,
                        &config.venue,
                        Self::teams(config),
                        quality,
                        config.crowd.as_deref(),
                    )?)
                }
                n if Bringup::raises_a_bank(n) => self
                    .terraces
                    .as_mut()
                    .ok_or("missing terraces")?
                    .raise(surface)?,
                7 => self
                    .ground
                    .as_mut()
                    .ok_or("missing turf")?
                    .boards(surface)?,
                9 => self.dome = Some(Dome::new(surface)?),
                11 => self.ball = Some(Football::new(surface)?),
                13 => {
                    self.ring = Some(Ring::new(surface)?);
                    Shadow::fit(&mut self.shadow, surface, quality.tier(), surface.limit)?;
                }
                n if Bringup::cuts_a_grain(n) => {
                    players.cut_next(surface)?;
                }
                _ => return Err("unassigned stadium course".into()),
            }
            surface.check("preparing the ground")?;
            progress.built(quality.footprint());
        }
        if !progress.complete() || self.pending != 0 {
            return Ok(None);
        }
        quality.start();
        let terraces = self.terraces.take().ok_or("missing terraces")?;
        if terraces.remaining() != 0 {
            return Err("unfinished stands".into());
        }
        Ok(Some(Stadium {
            daylight: self.daylight.take().ok_or("missing daylight")?,
            caster: self.caster.take().ok_or("missing depth program")?,
            compose: self.compose.take().ok_or("missing composition program")?,
            captions: self.captions.take().ok_or("missing caption program")?,
            quads: Quads::new(surface)?,
            shadow: self.shadow.take(),
            ground: self.ground.take().ok_or("missing pitch")?,
            dome: self.dome.take().ok_or("missing sky")?,
            terraces,
            goals: self.goals.take().ok_or("missing goals")?,
            ball: self.ball.take().ok_or("missing ball")?,
            ring: self.ring.take().ok_or("missing ring")?,
        }))
    }
}

pub(super) struct Stadium {
    daylight: Lighting,
    caster: Program,
    compose: Program,
    captions: Program,
    quads: Quads,
    shadow: Option<Shadow>,
    ground: Ground,
    dome: Dome,
    terraces: Terraces,
    pub goals: Goals,
    ball: Football,
    ring: Ring,
}

impl Stadium {
    pub fn captions(
        &mut self,
        surface: &Surface,
        targets: &Targets,
        overlay: &mut Overlay,
    ) -> Result<(), JsValue> {
        targets.begin_overlay()?;
        self.quads.draw(surface, &self.captions, overlay)?;
        targets.display(&self.compose)
    }

    fn shadows(
        &mut self,
        surface: &Surface,
        view: &View,
        players: &mut Players,
        ball: bool,
        camera: &Frustum,
    ) -> Result<(), JsValue> {
        let Some(shadow) = &self.shadow else {
            return Ok(());
        };
        let caster = &self.caster;
        shadow.begin(&surface.gl, caster)?;
        players.shadow(surface, caster, view.lineup.on(), camera)?;
        Shadow::draw(surface, caster, &mut self.goals.frames, Held::Ground)?;
        if ball {
            Shadow::draw(surface, caster, &mut self.ball.draws, Held::Ground)?;
        }
        Shadow::draw(surface, caster, &mut self.ground.draws, Held::Ground)?;
        for bank in self.terraces.visible(view.eye()) {
            Shadow::draw(surface, caster, bank, Held::Ground)?;
        }
        Ok(())
    }

    pub fn draw(
        &mut self,
        surface: &Surface,
        targets: &Targets,
        quality: &Quality,
        view: &View,
        players: &mut Players,
        overlay: &mut Overlay,
    ) -> Result<usize, JsValue> {
        let ball = &players.squad.ball;
        let drawn = ball.drawn;
        if let Some(point) = drawn {
            self.ball.place(point, ball.rotation);
        }
        if let Some(matrix) = view.ring {
            self.ring.place(matrix);
        }
        self.terraces.react(&players.squad.aftermath)?;
        self.dome.follow(view.eye());
        Shadow::fit(&mut self.shadow, surface, quality.tier(), surface.limit)?;
        let camera = Frustum::new(view.clip);
        self.shadows(surface, view, players, drawn.is_some(), &camera)?;
        let gl = &surface.gl;
        gl.clear_color(0.024, 0.025, 0.029, 1.);
        let size = targets.begin()?;
        let light = &self.daylight;
        let samples = quality.samples();
        light.begin(surface, size, view.clip, view.eye(), self.shadow.as_ref())?;
        let bind = |m: &Material<Map>| light.material(gl, m, samples);
        self.ground.draw(surface, view.eye(), bind)?;
        for bank in self.terraces.visible(view.eye()) {
            bank.draw(surface, Held::Ground, bind)?;
        }
        for crowd in self.terraces.spectators(view.eye(), &camera) {
            crowd.draw(surface, Held::Crowd, bind)?;
        }
        self.dome.draws.draw(surface, Held::Ground, bind)?;
        self.goals.frames.draw(surface, Held::Ground, bind)?;
        if drawn.is_some() {
            self.ball.draws.draw(surface, Held::Ground, bind)?;
        }
        let visible = players.draw(
            surface,
            light,
            samples,
            view.lineup.on(),
            view.subject.first_person(),
            &camera,
        )?;
        players.patches.draw(surface, Held::Squad, bind)?;
        if drawn.is_some() {
            self.ball.patch.draw(surface, Held::Ground, bind)?;
        }
        if view.ring.is_some() {
            self.ring.draws.draw(surface, Held::Ground, bind)?;
        }
        self.goals.cords.draw(surface, Held::Ground, bind)?;
        targets.begin_overlay()?;
        self.quads.draw(surface, &self.captions, overlay)?;
        targets.compose(&self.compose)?;
        Ok(visible)
    }
}
