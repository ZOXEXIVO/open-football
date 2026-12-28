use super::scoreboard::{FullTime, Scoreboard};
use super::teamsheet::TeamSheet;
use super::watermark::Watermark;
use crate::app::config::ViewerConfig;
use crate::players::actors::Actors;
use crate::players::body::Physique;
use crate::recording::loader::Recording;
use crate::render::color::Color;
use crate::render::overlay::{Bounds, Face, Icon, Ink, Overlay, Text};
use crate::render::{Squad, View};
use crate::scene::field::Field;
use glam::{Vec2, Vec3};

pub(super) struct Person {
    pub first: String,
    pub last: String,
    pub number: String,
    pub starter: bool,
}
pub(super) struct Side {
    pub club: String,
    pub shirt: Color,
    pub ink: Color,
    pub people: Vec<Person>,
    pub scorers: Vec<String>,
    pub goals: String,
}
impl Side {
    fn new(config: &ViewerConfig, home: bool, scorers: Vec<String>, goals: u32) -> Self {
        let (club, colors, fallback) = if home {
            (&config.home_name, &config.home, Color::srgb(0., 0.19, 0.49))
        } else {
            (&config.away_name, &config.away, Color::srgb(0.70, 0.25, 0.))
        };
        let people = config
            .players
            .iter()
            .filter(|p| p.is_home == home)
            .map(|p| Person {
                first: p.first_name.clone(),
                last: p.last_name.to_uppercase(),
                number: p.shirt_number.to_string(),
                starter: p.starting,
            })
            .collect();
        Self {
            club: club.to_uppercase(),
            shirt: colors.background_color(fallback),
            ink: colors.foreground_color(Color::WHITE),
            people,
            scorers,
            goals: goals.to_string(),
        }
    }
}
pub struct Captions {
    pub(super) sides: [Side; 2],
    pub(super) bench: String,
    pub(super) heading: String,
    pub(super) card: FullTime,
    pub(super) score: [String; 2],
    drawn: [u32; 2],
    pub clock: String,
    read: Option<(u64, bool)>,
    notice: Face,
}
impl Captions {
    pub fn new(config: &ViewerConfig) -> Self {
        let (home, away) = FullTime::scorers(config);
        let (one, two) = Scoreboard::tally(config, f64::INFINITY);
        Self {
            sides: [
                Side::new(config, true, home, one),
                Side::new(config, false, away, two),
            ],
            heading: config.labels.full_time.to_uppercase(),
            bench: config.labels.substitutes.to_uppercase(),
            card: FullTime::default(),
            score: ["0".to_owned(), "0".to_owned()],
            drawn: [0; 2],
            clock: String::new(),
            read: None,
            notice: Face::all([
                config.labels.loading.as_str(),
                config.labels.no_recording.as_str(),
            ]),
        }
    }
    pub(super) fn ink(color: Color) -> Ink {
        color.to_f32_array()
    }

    pub fn advance(&mut self, delta: f32, config: &ViewerConfig, recording: &Recording) -> bool {
        let changed = self.card.advance(delta, &recording.playback);
        let reading = recording.playback.clock_reading();
        if self.read != Some(reading) {
            self.read = Some(reading);
            self.clock = recording.playback.clock_label(&config.labels);
        }
        let (home, away) = Scoreboard::tally(config, recording.playback.time_ms);
        for (i, wanted) in [home, away].into_iter().enumerate() {
            if wanted != self.drawn[i] {
                self.drawn[i] = wanted;
                self.score[i] = wanted.to_string();
            }
        }
        changed
    }

    /// The cut obscures player labels. Controls and cards sit above both
    /// the cut and the full-time scrim.
    pub fn under(
        &self,
        canvas: &mut Overlay,
        config: &ViewerConfig,
        view: &View,
        squad: &Squad,
        recording: &mut Recording,
        states: bool,
    ) {
        if !view.lineup.on() {
            Self::players(canvas, config, view, squad, recording, states);
        }
        let whole = Bounds::new(0., 0., canvas.size.x, canvas.size.y);
        if view.dip > 0. {
            canvas.icon(whole, Icon::Dip, [0.031, 0.047, 0.071, view.dip]);
        }
        self.card.scrim(canvas, whole);
    }
    pub fn over(
        &self,
        canvas: &mut Overlay,
        config: &ViewerConfig,
        view: &View,
        squad: &Squad,
        recording: &Recording,
        clock_opacity: f32,
    ) {
        let empty = recording.spans.nothing_recorded();
        if empty || !recording.loader.ready {
            let label = if empty {
                &config.labels.no_recording
            } else {
                &config.labels.loading
            };
            // The halfway line passes directly behind the centre of the text.
            let text = Text::new(15., [0.95, 0.96, 1., 1.]).face(self.notice);
            let width = canvas.width(label, text).min((canvas.size.x - 32.).max(1.));
            let at = Vec2::new(canvas.size.x * 0.5, canvas.size.y * 0.46 + 9.);
            canvas.rect(
                Bounds::centered(at, width + 24., 32.),
                [0.03, 0.05, 0.08, 0.92],
                6.,
            );
            canvas.fit(Bounds::centered(at, width, 18.), label, text);
        }
        if view.lineup.presenting() {
            TeamSheet::draw(canvas, self);
        } else if !self.card.showing() {
            Scoreboard::draw(canvas, self, &squad.aftermath, clock_opacity);
        }
        Watermark::draw(canvas);
        self.card.draw(canvas, self);
    }

    fn players(
        canvas: &mut Overlay,
        config: &ViewerConfig,
        view: &View,
        squad: &Squad,
        recording: &mut Recording,
        states: bool,
    ) {
        let first_person = view.subject.first_person();
        for slot in squad
            .players
            .iter()
            .filter(|s| s.visible_from(first_person))
        {
            let base = slot.root.translation;
            if base.z.abs() > Field::HALF_WIDTH + Actors::PLATE_TOUCHLINE {
                continue;
            }
            let top = base + Vec3::Y * Physique::STATURE * slot.root.scale.y;
            let (Some(boots), Some(crown)) = (view.project(base), view.project(top)) else {
                continue;
            };
            let y = boots.y + (boots.y - crown.y).abs().max(6.) * Actors::LABEL_GAP;
            let mut area = Bounds::new((boots.x - 44.).round(), y.round(), 88., 14.4);
            let id = slot.actor.id;
            let Some(name) = config
                .players
                .iter()
                .find(|p| p.id == id)
                .map(|p| p.last_name.as_str())
            else {
                continue;
            };
            if first_person.is_none() {
                Self::plate(canvas, area, name, 12., [0.95, 0.96, 1., 1.]);
            }
            if config.debug
                && states
                && let Some(state) = recording
                    .tracks
                    .states
                    .get_mut(&id)
                    .and_then(|track| track.name_at(recording.playback.time_ms))
            {
                area.y += area.h;
                Self::plate(canvas, area, state, 11., [1., 0.93, 0.4, 1.]);
            }
        }
    }
    fn plate(canvas: &mut Overlay, area: Bounds, name: &str, size: f32, ink: Ink) {
        let shadow = Bounds {
            x: area.x + 1.,
            y: area.y + 1.,
            ..area
        };
        canvas.fit(shadow, name, Text::new(size, [0., 0., 0., 0.85]));
        canvas.fit(area, name, Text::new(size, ink));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recording::playback::Playback;
    use crate::recording::replay::StateEntry;
    use serde_json::{from_value, json};

    fn pitch() -> (ViewerConfig, Squad, View) {
        let config = ViewerConfig::of_players(
            from_value(json!([
                {"id": 10, "shirt_number": 10, "last_name": "Lee", "position": "ST", "is_home": true},
                {"id": 11, "shirt_number": 11, "last_name": "Ali", "position": "ST", "is_home": true},
                {"id": 20, "shirt_number": 5, "last_name": "Diaz", "position": "DC", "is_home": false}
            ]))
            .unwrap(),
        );
        let mut squad = Squad::new(config.players.iter().map(|p| (p.id, false, p.is_home)));
        for (slot, x) in squad.players.iter_mut().zip([0., -12., 12.]) {
            slot.shown = true;
            slot.root.translation.x = x;
        }
        // Keep the projection fixed so a camera turn cannot hide a stray label.
        let mut view = View::default();
        view.resize(Vec2::new(800., 450.), 800, 450);
        (config, squad, view)
    }

    #[test]
    fn play_shows_all_surnames_except_in_first_person() {
        let (config, squad, mut view) = pitch();
        let mut recording = Recording::new(Playback::new(10000.));
        recording.playback.playing = true;
        let mut canvas = Overlay::default();
        let mut names = |view: &View| {
            canvas.begin(view.logical, 800, 450);
            Captions::players(&mut canvas, &config, view, &squad, &mut recording, false);
            canvas.boxes().count()
        };
        let all = 2 * "LeeAliDiaz".len();
        assert_eq!(names(&view), all);
        view.pick(view.project(Vec3::Y).unwrap(), &squad);
        assert_eq!(view.subject.id(), Some(10));
        assert_eq!(names(&view), all);
        view.first_person(10, &squad);
        assert_eq!(names(&view), 0);
        view.reset();
        assert_eq!(names(&view), all);
    }

    #[test]
    fn surnames_follow_the_camera_while_paused() {
        let (config, squad, mut view) = pitch();
        let mut recording = Recording::new(Playback::new(10000.));
        let mut canvas = Overlay::default();
        let mut labels = |view: &View| {
            canvas.begin(view.logical, 800, 450);
            Captions::players(&mut canvas, &config, view, &squad, &mut recording, false);
            canvas.boxes().collect::<Vec<_>>()
        };

        let broadcast = labels(&view);
        for slot in &squad.players {
            let x = view.project(slot.root.translation).unwrap().x;
            assert!(broadcast.iter().any(|b| (b.center().x - x).abs() < 20.));
        }
        view.first_person(10, &squad);
        assert!(labels(&view).is_empty());
        view.first_person(20, &squad);
        assert!(labels(&view).is_empty());
        view.pick(view.project(Vec3::Y).unwrap(), &squad);
        assert_eq!(view.subject.id(), Some(10));
        assert_eq!(labels(&view), broadcast);
        view.first_person(10, &squad);
        view.reset();
        assert_eq!(labels(&view), broadcast);
    }

    #[test]
    fn first_person_keeps_only_other_players_debug_states() {
        let (mut config, squad, mut view) = pitch();
        config.debug = true;
        let mut recording = Recording::new(Playback::new(10000.));
        for player in &config.players {
            let track = recording.tracks.states.entry(player.id).or_default();
            track.merge(vec![StateEntry {
                t: 0,
                name: "Run".into(),
            }]);
        }
        view.first_person(10, &squad);
        let mut canvas = Overlay::default();
        canvas.begin(view.logical, 800, 450);
        Captions::players(&mut canvas, &config, &view, &squad, &mut recording, true);

        for slot in &squad.players {
            let x = view.project(slot.root.translation).unwrap().x;
            let glyphs = canvas.boxes().filter(|b| (b.center().x - x).abs() < 44.);
            // Each letter of Run has a shadow and a foreground glyph.
            assert_eq!(glyphs.count(), if slot.actor.id == 10 { 0 } else { 6 });
        }
    }
}
