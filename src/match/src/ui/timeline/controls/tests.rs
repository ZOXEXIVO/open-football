use super::*;
use crate::app::input::InputQueue;
use crate::recording::playback::Playback;
use glam::Vec3;

struct Pointer {
    controls: Controls,
    input: Input,
    view: View,
    squad: Squad,
    recording: Recording,
}
impl Pointer {
    const ON: Vec2 = Vec2::new(95., 45.);
    const OFF: Vec2 = Vec2::new(300., 300.);
    fn new() -> Self {
        let mut controls = Controls::default();
        controls.bar.boxes[0] = Bounds::centered(Self::ON, 40., 20.);
        Self {
            controls,
            input: Input::default(),
            view: View::default(),
            squad: Squad::default(),
            recording: Recording::new(Playback::new(10000.)),
        }
    }
    fn pitch() -> (Self, Vec2) {
        let mut p = Self::new();
        p.squad = Squad::new([(10, false, true), (20, true, false)]);
        p.squad.players[1].root.translation = Vec3::new(8., 0., 10.);
        for player in &mut p.squad.players {
            player.shown = true;
            player.dress();
            player.pose();
        }
        p.view.resize(Vec2::new(800., 450.), 1600, 900);
        p.view.follow(0., true, &p.squad);
        let at = p.view.project(Vec3::Y).unwrap();
        (p, at)
    }
    fn cursor(at: Vec2) -> InputEvent {
        InputEvent::Cursor { x: at.x, y: at.y }
    }
    fn button(button: u16, pressed: bool) -> InputEvent {
        InputEvent::Button { button, pressed }
    }
    fn click(&mut self, button: u16, at: Vec2) {
        self.run([
            Self::cursor(at),
            Self::button(button, true),
            Self::button(button, false),
        ]);
    }
    fn through_eyes() -> Self {
        let (mut p, at) = Self::pitch();
        p.click(2, at);
        p.view.frame(0.04, &p.recording, &p.squad);
        assert_eq!(p.view.subject.first_person(), Some(10));
        p
    }
    fn run(&mut self, events: impl IntoIterator<Item = InputEvent>) {
        let queue = InputQueue::default();
        for e in events {
            queue.push(e);
        }
        self.input.drain(&queue);
        self.controls.commands(
            &self.input,
            &mut self.view,
            &self.squad,
            &mut self.recording,
            0.04,
        );
    }
    fn frame(&mut self, at: Option<Vec2>, down: bool, up: bool) -> Press {
        let mut events =
            vec![at.map_or(InputEvent::Leave, |p| InputEvent::Cursor { x: p.x, y: p.y })];
        if down {
            events.push(InputEvent::Button {
                button: 0,
                pressed: true,
            });
        }
        if up {
            events.push(InputEvent::Button {
                button: 0,
                pressed: false,
            });
        }
        self.run(events);
        self.controls.press(Action::Play)
    }
}
#[test]
fn the_transport_yields_to_play_and_returns_on_input() {
    let (mut p, at) = Pointer::pitch();
    let mut config = ViewerConfig::of_players(vec![]);
    let opacity = |p: &Pointer, config: &ViewerConfig| p.controls.opacity(config, &p.recording);
    p.recording.playback.playing = true;
    p.run([Pointer::cursor(at)]);
    for _ in 0..79 {
        p.run([]);
    }
    assert!((0.3..0.7).contains(&opacity(&p, &config)));
    for _ in 0..10 {
        p.run([]);
    }
    assert_eq!(opacity(&p, &config), 0.);
    config.debug = true;
    assert_eq!(opacity(&p, &config), 1.);
    config.debug = false;
    p.run([Pointer::cursor(Vec2::new(120., 440.))]);
    assert_eq!(opacity(&p, &config), 1.);
    for _ in 0..90 {
        p.run([]);
    }
    assert_eq!(opacity(&p, &config), 1.);
    p.run([InputEvent::Leave]);
    for _ in 0..90 {
        p.run([]);
    }
    assert_eq!(opacity(&p, &config), 0.);
    p.recording.playback.playing = false;
    assert_eq!(opacity(&p, &config), 1.);
}

#[test]
fn touch_and_slow_motion_keep_the_transport_available() {
    let (mut p, _) = Pointer::pitch();
    let config = ViewerConfig::of_players(vec![]);
    p.recording.playback.playing = true;
    p.recording.playback.speed = 0.5;
    for _ in 0..90 {
        p.run([]);
    }
    assert_eq!(p.controls.opacity(&config, &p.recording), 1.);
    p.recording.playback.speed = 1.;
    p.run(
        [FingerPhase::Started, FingerPhase::Ended].map(|phase| InputEvent::Touch {
            id: 1,
            x: 120.,
            y: 120.,
            phase,
        }),
    );
    for _ in 0..90 {
        p.run([]);
    }
    assert_eq!(p.controls.opacity(&config, &p.recording), 1.);
}

#[test]
fn a_pointer_resting_on_a_control_hovers_it_and_leaving_lets_go() {
    let mut pointer = Pointer::new();
    assert_eq!(
        pointer.frame(Some(Pointer::ON), false, false),
        Press::Hovered
    );
    assert_eq!(pointer.frame(Some(Pointer::OFF), false, false), Press::None);
    assert_eq!(pointer.frame(None, false, false), Press::None);
}

#[test]
fn a_press_holds_until_release_wherever_the_pointer_goes() {
    let mut pointer = Pointer::new();
    assert_eq!(
        pointer.frame(Some(Pointer::ON), true, false),
        Press::Pressed
    );
    assert_eq!(
        pointer.frame(Some(Pointer::OFF), false, false),
        Press::Pressed
    );
    assert_eq!(pointer.frame(Some(Pointer::OFF), false, true), Press::None);
}

#[test]
fn releasing_over_the_control_leaves_it_hovered() {
    let mut pointer = Pointer::new();
    pointer.frame(Some(Pointer::ON), true, false);
    assert_eq!(
        pointer.frame(Some(Pointer::ON), false, true),
        Press::Hovered
    );
}

#[test]
fn a_click_inside_one_frame_is_pressed_for_that_frame() {
    let mut pointer = Pointer::new();
    assert_eq!(pointer.frame(Some(Pointer::ON), true, true), Press::Pressed);
    assert_eq!(
        pointer.frame(Some(Pointer::ON), false, false),
        Press::Hovered
    );
}

#[test]
fn a_press_that_starts_elsewhere_does_not_press_what_it_drags_over() {
    let mut pointer = Pointer::new();
    assert_eq!(pointer.frame(Some(Pointer::OFF), true, false), Press::None);
    assert_eq!(
        pointer.frame(Some(Pointer::ON), false, false),
        Press::Hovered
    );
}

#[test]
fn a_hidden_control_is_neither_hovered_nor_pressed() {
    let mut pointer = Pointer::new();
    pointer.controls.bar.boxes[0] = Bounds::default();
    assert_eq!(pointer.frame(Some(Pointer::ON), true, false), Press::None);
}
#[test]
fn hovering_keeps_an_unchanged_control_idle() {
    let mut pointer = Pointer::new();
    for _ in 0..3 {
        assert_eq!(
            pointer.frame(Some(Pointer::ON), false, false),
            Press::Hovered
        );
        assert!(pointer.controls.clicked.is_none() && pointer.controls.captured.is_none());
    }
}

fn touch(id: u64, point: Vec2, phase: FingerPhase) -> InputEvent {
    InputEvent::Touch {
        id,
        x: point.x,
        y: point.y,
        phase,
    }
}
fn key(code: &str, pressed: bool) -> InputEvent {
    InputEvent::Key {
        code: code.into(),
        pressed,
        repeat: false,
    }
}
#[test]
fn the_drawn_bounds_and_gestures_survive_resize_and_fullscreen() {
    use FingerPhase::{Canceled, Ended, Moved, Started};
    let mut p = Pointer::new();
    p.squad = Squad::new([(10, false, true)]);
    p.squad.players[0].shown = true;
    let config = ViewerConfig::of_players(vec![]);
    let mut canvas = Overlay::default();
    let mut cards = Captions::new(&config);
    p.recording.spans.set(vec![(0., 2000.), (8000., 10000.)]);
    for (w, h, dpr) in [(640, 360, 1), (1920, 1080, 1), (390, 844, 3), (944, 540, 2)] {
        let size = Vec2::new(w as f32, h as f32);
        p.view.resize(size, w * dpr, h * dpr);
        p.view.follow(0., true, &p.squad);
        canvas.begin(size, w * dpr, h * dpr);
        cards.advance(0., &config, &p.recording);
        p.controls.layout(&mut canvas, &config, &cards);
        p.controls
            .draw(&mut canvas, &config, &cards, &p.view, &p.recording);
        for action in [
            Action::Seek,
            Action::Sound,
            Action::Play,
            Action::Camera,
            Action::Speed,
        ] {
            let area = p.controls.bar.get(action);
            assert!(
                canvas
                    .boxes()
                    .any(|b| b.center().distance(area.center()) < 0.01)
            );
            assert_eq!(p.controls.bar.hit(area.center()), Some(action));
        }
        let at = p.view.project(Vec3::Y).unwrap();
        p.run([touch(1, at, Started), touch(1, at, Ended)]);
        assert_eq!(p.view.subject.id(), Some(10));
        p.run([key("Escape", true), key("Escape", false)]);
        assert!(!p.view.subject.locked());
        p.run([
            touch(1, at, Started),
            touch(1, at + Vec2::X * 60., Moved),
            touch(1, at, Ended),
        ]);
        assert!(p.view.moved() && !p.view.subject.locked());
        p.run([
            touch(1, at, Started),
            touch(2, at + Vec2::X * 40., Started),
            touch(2, at + Vec2::X * 80., Moved),
            touch(2, at + Vec2::X * 80., Ended),
            touch(1, at, Ended),
        ]);
        assert_eq!(p.view.zoom.factor, 2.);
        assert!(!p.view.subject.locked());
        let stick = Vec2::new(58., size.y - 102.);
        let lift = Vec2::new(size.x - 31., size.y - 117.);
        p.run([
            touch(1, stick, Started),
            touch(1, stick - Vec2::Y * 44., Moved),
            touch(2, lift, Started),
        ]);
        assert!(p.view.flight.airborne());
        let drive = p.controls.gesture.drive(size);
        assert!(drive.boost && drive.push.y == 1. && drive.push.z == 1.);
        p.run([touch(2, lift, Canceled), touch(1, stick, Ended)]);
        assert_eq!(p.controls.gesture.drive(size).push, Vec3::ZERO);
        let reset = p.controls.bar.get(Action::Camera).center();
        p.run([touch(3, reset, Started), touch(3, reset, Ended)]);
        assert!(!p.view.moved());
        let band = p.controls.bar.get(Action::Seek);
        let mid = band.center();
        p.run([touch(5, mid - Vec2::X * band.w * 0.1, Started)]);
        assert_eq!(p.recording.playback.time_ms, 2000.);
        p.run([
            touch(5, mid + Vec2::X * band.w * 0.1, Moved),
            touch(5, mid + Vec2::X * band.w * 0.1, Ended),
        ]);
        assert_eq!(p.recording.playback.time_ms, 8000.);
        assert!(!p.view.moved());
    }
}

#[test]
fn transport_actions_and_keyboard_edges_are_consumed_once() {
    let mut p = Pointer::new();
    let config = ViewerConfig::of_players(vec![]);
    let mut canvas = Overlay::default();
    canvas.begin(Vec2::new(800., 450.), 800, 450);
    p.controls
        .layout(&mut canvas, &config, &Captions::new(&config));
    let before = p.recording.playback.playing;
    p.run([
        key("Space", true),
        key("Space", true),
        key("Space", false),
        key("BracketRight", true),
    ]);
    assert_ne!(p.recording.playback.playing, before);
    assert_eq!(p.recording.playback.speed, 2.);
    p.run([key("ShiftLeft", true)]);
    for action in [Action::Speed, Action::Sound, Action::Play] {
        let at = p.controls.bar.get(action).center();
        p.frame(Some(at), true, true);
    }
    assert!(p.controls.muted);
    assert_eq!(p.recording.playback.playing, before);
    assert_eq!(p.recording.playback.speed, 1.);
}

#[test]
fn right_click_remembers_the_player_under_the_press() {
    let (mut p, at) = Pointer::pitch();
    p.run([Pointer::cursor(at), Pointer::button(2, true)]);
    assert!(!p.view.moved());
    p.squad.players[0].root.translation.x += 8.;
    p.squad.players[1].root.translation = Vec3::ZERO;
    p.run([
        Pointer::cursor(at + Vec2::new(3., 4.)),
        Pointer::button(2, false),
    ]);
    assert_eq!(p.view.subject.first_person(), Some(10));
    assert_eq!(p.view.orbit.bearing, 0.);
    p.click(2, Vec2::new(25., 250.));
    assert_eq!(p.view.subject.first_person(), Some(10));
    p.click(2, at);
    assert_eq!(p.view.subject.first_person(), Some(20));
}

#[test]
fn right_drag_uses_the_whole_displacement_and_cannot_turn_back_into_a_click() {
    let (mut p, at) = Pointer::pitch();
    p.run([
        Pointer::cursor(at),
        Pointer::button(2, true),
        Pointer::cursor(at + Vec2::X * 4.),
    ]);
    assert!(!p.view.moved());
    p.run([Pointer::cursor(at + Vec2::X * 6.)]);
    assert!((p.view.orbit.bearing - 0.036).abs() < 1e-5);
    p.run([Pointer::cursor(at), Pointer::button(2, false)]);
    assert!(!p.view.moved());
    p.run([
        Pointer::cursor(at),
        Pointer::button(1, true),
        Pointer::cursor(at + Vec2::X),
    ]);
    assert!((p.view.orbit.bearing - 0.006).abs() < 1e-5);
    p.run([Pointer::button(1, false)]);
    assert!(!p.view.subject.locked());
}

#[test]
fn canceled_and_obscured_right_clicks_do_not_select_or_activate_controls() {
    let (mut p, at) = Pointer::pitch();
    for cancel in [
        InputEvent::Leave,
        InputEvent::Focus { focused: false },
        key("Escape", true),
    ] {
        p.run([
            Pointer::cursor(at),
            Pointer::button(2, true),
            cancel,
            Pointer::cursor(at),
            Pointer::button(2, false),
        ]);
        assert!(!p.view.moved());
    }
    p.run([Pointer::cursor(at), Pointer::button(2, true)]);
    p.squad.players[0].shown = false;
    p.run([Pointer::button(2, false)]);
    assert!(!p.view.moved());
    p.squad.players[0].shown = true;
    p.controls.bar.boxes[0] = Bounds::centered(at, 40., 20.);
    let playing = p.recording.playback.playing;
    p.click(2, at);
    assert_eq!(p.recording.playback.playing, playing);
    assert!(!p.view.moved());
    p.controls.bar.boxes[0] = Bounds::default();
    p.view.logical.y = at.y + 10.;
    p.click(2, at);
    assert!(!p.view.moved());
}

#[test]
fn right_click_replaces_external_follow_or_flight() {
    let (mut p, at) = Pointer::pitch();
    p.click(0, at);
    p.view.frame(0.6, &p.recording, &p.squad);
    assert_eq!(p.view.subject.id(), Some(10));
    assert!(p.view.ring.is_some());
    assert_eq!(p.view.subject.grip(), 1.);
    let player = p.view.project(Vec3::Y).unwrap();
    p.click(2, player);
    p.view.frame(0.04, &p.recording, &p.squad);
    assert_eq!(p.view.subject.first_person(), Some(10));
    assert!(p.view.ring.is_none());
    assert_eq!(p.view.subject.grip(), 0.);
    p.view.reset();
    p.view.frame(0.04, &p.recording, &p.squad);
    p.run([key("KeyW", true)]);
    p.run([key("KeyW", false)]);
    assert!(p.view.flight.airborne());
    p.click(2, p.view.project(Vec3::Y).unwrap());
    assert_eq!(p.view.subject.first_person(), Some(10));
    assert!(!p.view.flight.airborne());
}

#[test]
fn primary_picks_escape_and_reset_leave_first_person() {
    let mut p = Pointer::through_eyes();
    let at = p
        .view
        .project(p.squad.players[1].root.translation + Vec3::Y)
        .unwrap();
    p.click(0, at);
    p.view.frame(0.04, &p.recording, &p.squad);
    assert_eq!(p.view.subject.id(), Some(20));
    assert!(p.view.subject.first_person().is_none() && p.view.ring.is_some());

    for action in 0..3 {
        let mut p = Pointer::through_eyes();
        p.view.wheel(4., false);
        match action {
            0 => p.run([key("Escape", true)]),
            1 => p.click(0, Vec2::new(32., 320.)),
            _ => {
                p.controls.bar.boxes[Action::Camera as usize] =
                    Bounds::centered(Pointer::OFF, 40., 20.);
                p.click(0, Pointer::OFF);
                assert_eq!(p.view.zoom.factor, 1.);
            }
        }
        p.view.frame(0.04, &p.recording, &p.squad);
        assert!(!p.view.subject.locked() && p.view.ring.is_none());
        assert!(p.view.eye().distance(View::default().eye()) < 1e-4);
    }
}

#[test]
fn orbit_and_flight_take_control_while_pinch_keeps_the_same_eyes() {
    use FingerPhase::{Ended, Moved, Started};
    let at = Pointer::OFF;
    for button in [1, 2] {
        let mut p = Pointer::through_eyes();
        p.run([
            Pointer::cursor(at),
            Pointer::button(button, true),
            Pointer::cursor(at + Vec2::X * 50.),
            Pointer::button(button, false),
        ]);
        assert!(!p.view.subject.locked() && p.view.orbit.bearing > 0.2);
    }
    let mut p = Pointer::through_eyes();
    let from = p.view.pose;
    p.run([
        touch(1, at, Started),
        touch(1, at + Vec2::X, Moved),
        touch(2, at + Vec2::X * 40., Started),
        touch(2, at + Vec2::X * 100., Moved),
        touch(2, at, Ended),
        touch(1, at, Ended),
    ]);
    p.view.frame(0.04, &p.recording, &p.squad);
    assert!(p.view.zoom.factor > 2. && p.view.fov < 65_f32.to_radians());
    assert_eq!(p.view.pose, from);
    p.run([
        touch(1, at, Started),
        touch(1, at + Vec2::X * 50., Moved),
        touch(1, at, Ended),
    ]);
    assert!(!p.view.subject.locked() && p.view.orbit.bearing > 0.2);

    let mut p = Pointer::through_eyes();
    let next = p.view.eye() + p.view.forward() * (26. * 0.04);
    p.run([key("KeyW", true)]);
    p.view.frame(0.04, &p.recording, &p.squad);
    assert!(p.view.flight.airborne() && !p.view.subject.locked());
    assert!(p.view.eye().distance(next) < 1e-5);
}
