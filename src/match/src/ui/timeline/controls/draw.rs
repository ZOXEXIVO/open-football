use super::{
    Action, Bar, Captions, Controls, Overlay, Press, Recording, Text, Timeline, Vec2, View,
    ViewerConfig,
};
use crate::render::overlay::{Align, Bounds, Icon};

impl Controls {
    pub fn draw(
        &self,
        canvas: &mut Overlay,
        config: &ViewerConfig,
        captions: &Captions,
        view: &View,
        recording: &Recording,
    ) {
        let size = canvas.size;
        let y = size.y - Timeline::BAR_HEIGHT;
        canvas.rect(
            Bounds::new(0., y, size.x, Timeline::BAR_HEIGHT),
            Captions::ink(Timeline::BAR),
            0.,
        );
        canvas.rect(
            Bounds::new(0., y, size.x, 1.),
            Captions::ink(Timeline::HAIRLINE),
            0.,
        );
        let play = self.bar.get(Action::Play);
        let color = match self.press(Action::Play) {
            Press::None => Timeline::GO,
            Press::Hovered => Timeline::GO_HOVER,
            Press::Pressed => Timeline::GO_PRESSED,
        };
        canvas.rect(play, Captions::ink(color), 3.);
        let icon = if recording.playback.playing {
            Icon::Pause
        } else {
            Icon::Play
        };
        let side = 12. * self.bar.scale;
        canvas.icon(Bounds::centered(play.center(), side, side), icon, [1.; 4]);
        self.track(canvas, config, captions, recording);
        self.chip(
            canvas,
            Action::Speed,
            &recording.playback.speed_label(),
            false,
        );
        self.chip(canvas, Action::Sound, "SOUND", !self.muted);
        self.chip(canvas, Action::Camera, "TV", view.moved());
        if config.debug {
            self.chip(canvas, Action::States, "STATES", self.states);
        }
        if config.instrumented() {
            let text = Text::new(11., Captions::ink(Timeline::INK_MUTED));
            canvas.fit(
                self.bar.get(Action::Zoom),
                &format!("{:.2}x", view.zoom.factor),
                text,
            );
            let area = self.bar.get(Action::Cost);
            for (i, line) in self.cost.lines().enumerate() {
                let top = area.center().y + (i as f32 - 1.) * 14.;
                canvas.fit(Bounds::new(area.x, top, area.w, 14.), line, text);
            }
            let area = Bounds::new(size.x - 110., 6., 102., 14.);
            canvas.label(
                Bounds {
                    x: area.x + 1.,
                    y: area.y + 1.,
                    ..area
                },
                &self.fps,
                Text::new(11., [0., 0., 0., 0.85]).align(Align::Right),
            );
            canvas.label(
                area,
                &self.fps,
                Text::new(11., [1., 1., 1., 0.85]).align(Align::Right),
            );
        }
        canvas.fit(
            self.bar.get(Action::Clock),
            &captions.clock,
            Bar::clock(config),
        );
        if let Some(hint) = Action::ORDER
            .into_iter()
            .filter(|a| self.press(*a) != Press::None)
            .find_map(Action::hint)
        {
            let text = Text::new(12., Captions::ink(Timeline::INK));
            let w = (canvas.width(hint, text) + 20.).min(size.x * 0.9);
            let panel = Bounds::new(16., y - 34.4, w, 26.4);
            canvas.rect(panel, Captions::ink(Timeline::BAR), 4.);
            canvas.fit(panel.inset(10.), hint, text);
        }
    }

    pub fn flight_pad(&self, canvas: &mut Overlay) {
        self.gesture.draw(canvas);
    }

    fn chip(&self, canvas: &mut Overlay, action: Action, label: &str, armed: bool) {
        let (fill, edge) = match (armed, self.press(action)) {
            (_, Press::Pressed) => (Timeline::CHIP_PRESSED, Timeline::CHIP_EDGE_HOVER),
            (true, Press::Hovered) => (Timeline::ARMED, Timeline::CHIP_EDGE_HOVER),
            (true, Press::None) => (Timeline::ARMED, Timeline::ARMED_EDGE),
            (false, Press::Hovered) => (Timeline::CHIP_HOVER, Timeline::CHIP_EDGE_HOVER),
            (false, Press::None) => (Timeline::CHIP, Timeline::CHIP_EDGE),
        };
        let b = self.bar.get(action);
        canvas.rect(b, Captions::ink(fill), 6.);
        canvas.stroke(b, Captions::ink(edge), 6., 1.);
        canvas.fit(
            b.inset(3.),
            label,
            Text::new(11., Captions::ink(Timeline::INK)),
        );
    }

    fn track(
        &self,
        canvas: &mut Overlay,
        config: &ViewerConfig,
        captions: &Captions,
        recording: &Recording,
    ) {
        let band = self.bar.get(Action::Seek);
        let h = Timeline::TRACK_HEIGHT;
        let rail = Bounds::centered(band.center(), band.w, h);
        let along = (rail.w * recording.playback.progress()).round();
        canvas.rect(rail, Captions::ink(Timeline::TRACK), h / 2.);
        canvas.rect(
            Bounds { w: along, ..rail },
            Captions::ink(Timeline::ACCENT),
            h / 2.,
        );
        let duration = recording.playback.duration_ms;
        if duration > 0. && recording.spans.partial() {
            let mut cursor = 0.;
            for (start, end) in recording
                .spans
                .spans()
                .iter()
                .copied()
                .chain([(duration, duration)])
            {
                if start > cursor {
                    let left = (cursor / duration).clamp(0., 1.) as f32;
                    let width = (start / duration).clamp(0., 1.) as f32 - left;
                    canvas.rect(
                        Bounds {
                            x: rail.x + left * rail.w,
                            w: width * rail.w,
                            ..rail
                        },
                        Captions::ink(Timeline::GAP),
                        0.,
                    );
                }
                cursor = cursor.max(end);
            }
        }
        canvas.rect(
            Bounds::new(rail.center().x, rail.y - 3., 2., h + 6.),
            [1., 1., 1., 0.55],
            0.,
        );
        if duration > 0. {
            Self::markers(canvas, rail, config, captions, duration);
        }
        let size = if self.cursor.is_some_and(|at| band.contains(at)) {
            Timeline::KNOB_SIZE_HOVER
        } else {
            Timeline::KNOB_SIZE
        };
        let at = Vec2::new(rail.x + along, rail.center().y);
        for n in 0..4 {
            let shadow = Bounds::centered(at + Vec2::Y, size, size).inset(-(n as f32));
            canvas.rect(shadow, [0., 0., 0., 0.16], shadow.w * 0.5);
        }
        canvas.rect(Bounds::centered(at, size, size), [1.; 4], size * 0.5);
    }

    fn markers(
        canvas: &mut Overlay,
        rail: Bounds,
        config: &ViewerConfig,
        captions: &Captions,
        duration: f64,
    ) {
        let mut pin = |time: f64, home: bool, icon: Icon| {
            let side = &captions.sides[usize::from(!home)];
            let (size, edge) = if icon == Icon::Goal {
                (Timeline::MARKER_SIZE, 0.75)
            } else {
                (Timeline::MARKER_SIZE_CHANCE, 0.45)
            };
            let x = rail.x + rail.w * (time / duration).clamp(0., 1.) as f32;
            let at = Vec2::new(x, rail.center().y);
            let b = Bounds::centered(at, size, size);
            canvas.rect(b, Captions::ink(side.shirt), size * 0.5);
            canvas.stroke(b, [1., 1., 1., edge], size * 0.5, 1.);
            let glyph = size * Timeline::MARKER_GLYPH;
            canvas.icon(
                Bounds::centered(at, glyph, glyph),
                icon,
                Captions::ink(side.ink),
            );
        };
        for sub in &config.substitutions {
            pin(
                sub.time,
                config.substitution_belongs_to_home(sub),
                Icon::Change,
            );
        }
        for chance in &config.chances {
            pin(
                chance.time,
                config.chance_belongs_to_home(chance),
                Icon::Chance,
            );
        }
        for goal in &config.goals {
            pin(goal.time, config.goal_belongs_to_home(goal), Icon::Goal);
        }
    }
}
