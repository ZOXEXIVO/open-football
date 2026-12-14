use crate::app::config::ViewerConfig;
use crate::broadcast::Grip;
use crate::players::aftermath::Aftermath;
#[cfg(test)]
use crate::recording::loader::Recording;
use crate::recording::playback::Playback;
use crate::render::color::Color;
use crate::render::overlay::{Align, Bounds, Overlay, Text as Letter};
use crate::ui::captions::Captions;
use crate::ui::plate::Plate;
use glam::Vec2;
/// The score bug in the corner of the picture.
pub struct Scoreboard;

impl Scoreboard {
    /// Where it sits. Top left, which is where a televised match puts it, and
    /// clear of the transport bar along the bottom and the flight controls
    /// above that.
    const MARGIN: f32 = 12.0;
    /// How tall the plate is. Its WIDTH is whatever the two names need — see
    /// the module note on why nothing here is truncated.
    const HEIGHT: f32 = 28.0;
    const CORNER: f32 = 6.0;

    /// The plate itself: white, and see-through enough that the match goes on
    /// behind it rather than stopping at its edge.
    const PANEL: Color = Color::srgba(1.0, 1.0, 1.0, 0.88);
    /// What is printed on it. Near-black rather than black, which is what a
    /// broadcast caption is set in and what keeps the plate from reading as a
    /// hole punched in the picture.
    const INK: Color = Plate::INK;

    const NAME: f32 = 11.0;
    const DIGITS: f32 = 16.0;
    /// Room for two figures, because a match can finish 10-0 and a plate that
    /// reflowed at the tenth goal would move the other club's name across the
    /// screen.
    const FIGURES: f32 = 17.0;
    /// How far a name is kept from the end of the plate and from the figure
    /// beside it.
    const BREATH: f32 = 9.0;
    /// The rule between the two figures, which is what makes them a score
    /// rather than two numbers that happen to be next to each other.
    const DASH: (f32, f32) = (8.0, 2.0);
    const DASH_INK: Color = Color::srgb(0.545, 0.58, 0.62);

    /// The goals either side had scored by `now`.
    ///
    /// A linear scan over the goal list, which is two or three entries and a
    /// dozen at the very worst — the same scan [`Aftermath`] makes of the same
    /// list, and for the same reason a cursor would be more code than the
    /// thing it saved.
    pub(super) fn draw(canvas: &mut Overlay, captions: &Captions, aftermath: &Aftermath) {
        let name = Letter::new(Self::NAME, Captions::ink(Self::INK));
        let digit = Letter::new(Self::DIGITS, name.ink);
        let mut clubs = [0.; 2];
        let mut chips = [0.; 2];
        for i in 0..2 {
            let club = &captions.sides[i].club;
            if !club.is_empty() {
                clubs[i] = canvas.width(club, name).ceil() + 2. * Self::BREATH;
            }
            chips[i] = (canvas.width(&captions.score[i], digit).ceil() + 8.).max(Self::FIGURES);
        }
        let separator = Self::DASH.0 + 10.;
        let figures = chips[0] + chips[1] + separator;
        let space = (canvas.size.x - 2. * Self::MARGIN - figures).max(0.);
        let share = (space / (clubs[0] + clubs[1]).max(1.)).min(1.);
        let width = (clubs[0] + clubs[1]) * share + figures;
        let mut x = Self::MARGIN;
        let y = Self::MARGIN;
        canvas.rect(
            Bounds::new(x, y, width, Self::HEIGHT),
            Captions::ink(Self::PANEL),
            Self::CORNER,
        );
        for (i, side) in captions.sides.iter().enumerate() {
            let w = clubs[i] * share;
            let inset = Self::BREATH * share;
            let left = if i == 0 { x } else { x + chips[i] };
            canvas.fit(
                Bounds::new(left + inset, y, w - 2. * inset, Self::HEIGHT),
                &side.club,
                name,
            );
            if i == 0 {
                x += w;
            }
            let chip = Bounds::new(x, y + 2., chips[i], Self::HEIGHT - 4.);
            let weight = aftermath.elation(i == 0);
            canvas.rect(
                chip,
                Captions::ink(side.shirt.with_alpha(weight.clamp(0., 1.))),
                4.,
            );
            let ink = Captions::ink(Self::mix(Self::INK, side.ink, weight));
            canvas.label(chip, &captions.score[i], Letter { ink, ..digit });
            if i == 0 {
                x += chips[0];
                canvas.rect(
                    Bounds::new(
                        x + 5.,
                        y + (Self::HEIGHT - Self::DASH.1) * 0.5,
                        Self::DASH.0,
                        Self::DASH.1,
                    ),
                    Captions::ink(Self::DASH_INK),
                    1.,
                );
                x += separator;
            }
        }
    }

    pub(super) fn tally(config: &ViewerConfig, now: f64) -> (u32, u32) {
        let mut score = (0, 0);
        for goal in &config.goals {
            if goal.time > now {
                continue;
            }
            if config.goal_belongs_to_home(goal) {
                score.0 += 1;
            } else {
                score.1 += 1;
            }
        }
        score
    }

    /// `rest` carried `weight` of the way to `lit`.
    ///
    /// The figure's ink, which has to travel from the plate's near-black to
    /// whatever the club prints its own numbers in and back again — and to
    /// arrive exactly on both, because a flash that ended a shade off would
    /// leave the plate a different colour after every goal.
    fn mix(rest: Color, lit: Color, weight: f32) -> Color {
        if weight <= Aftermath::NOTHING {
            return rest;
        }
        let weight = weight.clamp(0.0, 1.0);
        Color {
            red: rest.red + (lit.red - rest.red) * weight,
            green: rest.green + (lit.green - rest.green) * weight,
            blue: rest.blue + (lit.blue - rest.blue) * weight,
            alpha: rest.alpha + (lit.alpha - rest.alpha) * weight,
        }
    }
}

/// **The card the replay ends on**: the result, and the men who scored it.
///
/// # What the final whistle used to be
///
/// Nothing at all. [`Playback::advance`] parks the playhead on the duration and
/// clears `playing`; the twenty-two stop wherever the last sample left them and
/// the picture holds on a field of men standing still. On a goals-only
/// recording that arrives seconds after the last clip, so what a viewer is
/// shown is a replay FREEZING rather than a match ending — and the score, which
/// is the one thing anybody wants at that moment, is a bug the size of a
/// postage stamp in the corner.
///
/// So the replay ends the way a broadcast does: the picture goes down behind a
/// scrim and a card comes up over it carrying the result and the goalscorers.
/// The frozen stadium stays visible through it, which is what makes this read
/// as a caption over the match rather than as a page that has replaced it.
///
/// # The same plate the corner wears
///
/// White and see-through, with the names in near-black and each side's figure
/// on a chip of its own kit — which is [`Scoreboard`]'s own arrangement at
/// four times the size. That is the point: a viewer who has watched the corner
/// all match already knows how to read this, and two pieces of furniture that
/// said the same thing two different ways would be two things to learn rather
/// than one. The kit is on the chip and nowhere else, so a club that plays in
/// white gets an edge rather than a hole — see [`Self::PLATE_EDGE`].
///
/// Keep the transport above the card so viewers can seek back into play.
#[derive(Default)]
pub struct FullTime {
    /// How far the card has come up, 0..1.
    weight: f32,
}

impl FullTime {
    /// Seconds the card takes to come up, and to go back down.
    ///
    /// Long enough to read as an ending rather than as a graphic being
    /// switched on, and short enough that the score is legible before anybody
    /// has decided to reach for the rail.
    const RISE_TIME: f32 = 0.55;
    /// How far below its resting place the panel starts, in pixels. The lift
    /// is what separates the card from the scrim it comes up through; without
    /// it the two are one rectangle getting brighter.
    const RISE: f32 = 18.0;
    /// Below this there is nothing on the screen, and the sheet comes off it
    /// rather than being left at zero alpha — a transparent full-window quad is
    /// still a quad, drawn for the rest of the session.
    const NOTHING: f32 = 1e-3;

    /// The most scorers listed under one side before the rest become a count.
    ///
    /// The same five the page above the canvas shows before it folds the rest
    /// behind its own expander, so a hat-trick reads the same in both places
    /// and a 9-0 cannot grow the card off the bottom of a phone.
    const MOST: usize = 5;

    /// The dark the picture goes down behind. `#080c12` again — the ground the
    /// match page paints behind the stage and the colour the cut dips through,
    /// so the replay has one dark rather than three nearby ones.
    ///
    /// Heavy enough to put the picture behind the card and no heavier: a
    /// floodlit ground is most of what is on the screen at the final whistle,
    /// and a scrim that erased it would leave the replay ending on a dialog.
    const SCRIM: Color = Color::srgba(0.031, 0.047, 0.071, 0.62);
    /// …and the panel over it: the corner plate's own white, a little more of
    /// it because this one is the thing being looked at.
    const PANEL: Color = Color::srgba(1.0, 1.0, 1.0, 0.92);
    /// The clubs' own names, and the darkest thing on the card.
    const INK: Color = Plate::INK;
    /// The scorers, a step back from the clubs.
    const INK_SOFT: Color = Plate::INK_SOFT;
    /// The heading, a step back again.
    const INK_MUTED: Color = Plate::INK_MUTED;
    const HAIRLINE: Color = Plate::HAIRLINE;
    /// The edge round a chip, and the one thing on the card that is not there
    /// to be seen. A club can play in white, and a white chip on this panel is
    /// a hole in it rather than a score — so every chip is drawn with the same
    /// edge, for the same reason the pins on the seek rail wear theirs: the
    /// shape survives whatever the kit is.
    const PLATE_EDGE: Color = Plate::EDGE;

    /// How wide the panel is allowed to get, and the gutter it keeps from the
    /// edges of a window too narrow for that.
    const PANEL_WIDTH: f32 = 440.0;
    const GUTTER: f32 = 18.0;
    const CORNER: f32 = 14.0;
    /// The colour band across the top of the panel, one half per side. The
    /// crest this crate does not have: it says whose card this is in the two
    /// colours everything else in the viewer says it in.
    const BAND: f32 = 3.0;

    /// One side's chip, square and wide enough for two figures — a match can
    /// finish 10-0 and a card that reflowed at the tenth goal would drag both
    /// club names across the screen.
    const CHIP: f32 = 46.0;
    const DIGITS: f32 = 26.0;
    const CLUB: f32 = 12.0;
    /// Air between a club's name and the chip beside it.
    const BESIDE: f32 = 12.0;
    /// The bar between the two plates. The page sets the same separator as a
    /// five-pixel dot, which is a fine mark between two 30px numerals on white
    /// and a speck between two colour plates on black.
    const DASH: (f32, f32) = (10.0, 2.0);
    /// The dash is the one mark on the card that is neither a name, a figure
    /// nor a rule, and it is the faintest of them.
    const DASH_INK: Color = Color::srgb(0.706, 0.737, 0.769);
    const HEADING: f32 = 10.0;
    const SCORER: f32 = 12.0;

    /// **Who scored, as two lists of lines ready to be set.**
    ///
    /// Split out of the spawn because it is the half that is about football
    /// rather than about nodes, and it is the half worth asking without a
    /// screen: an own goal is listed under the side it was scored FOR, which is
    /// the one rule here that a list of scorers cannot be read off directly.
    /// [`ViewerConfig::goal_belongs_to_home`] owns it, the same way the bug and
    /// the celebration ask it.
    pub(super) fn advance(&mut self, delta: f32, playback: &Playback) -> bool {
        let was = self.weight;
        let wanted = f32::from(playback.at_full_time());
        self.weight = if playback.seeked {
            wanted
        } else {
            Grip::toward(self.weight, wanted, Self::RISE_TIME, delta)
        };
        was != self.weight
    }
    pub(super) fn scrim(&self, canvas: &mut Overlay, bounds: Bounds) {
        if self.showing() {
            canvas.rect(
                bounds,
                Captions::ink(Self::sheer(Self::SCRIM, Self::ease(self.weight))),
                0.,
            );
        }
    }

    pub(super) fn draw(&self, canvas: &mut Overlay, captions: &Captions) {
        if !self.showing() {
            return;
        }
        let alpha = Self::ease(self.weight);
        let ink = |color| Captions::ink(Self::sheer(color, alpha));
        let lines = captions
            .sides
            .iter()
            .map(|side| side.scorers.len().min(Self::MOST + 1))
            .max()
            .unwrap_or(0);
        let row = Self::SCORER * 1.2 + 5.;
        let body = Self::BAND + 44. + Self::HEADING * 1.2 + 16. + Self::CHIP;
        let height = body
            + if lines == 0 {
                0.
            } else {
                37. + lines as f32 * row - 5.
            };
        let width = (canvas.size.x - 2. * Self::GUTTER).clamp(0., Self::PANEL_WIDTH);
        let factor = ((canvas.size.y - 2. * Self::GUTTER) / height)
            .min(width / 210.)
            .clamp(0., 1.);
        if factor <= 0. {
            return;
        }
        let center = canvas.size * 0.5 + Vec2::Y * Self::RISE * (1. - alpha);
        let panel = Bounds::centered(center, width, height * factor);
        let area = |dx: f32, dy: f32, w: f32, h: f32| {
            Bounds::new(
                center.x + factor * dx,
                panel.y + factor * dy,
                w * factor,
                h * factor,
            )
        };
        let half = width / (2. * factor);
        canvas.rect(panel, ink(Self::PANEL), Self::CORNER * factor);
        let heading = area(
            24. - half,
            Self::BAND + 22.,
            half * 2. - 48.,
            Self::HEADING * 1.2,
        );
        canvas.fit(
            heading,
            &captions.heading,
            Letter::new(Self::HEADING * factor, ink(Self::INK_MUTED)),
        );
        let top = body - 22. - Self::CHIP;
        let dash = area(
            -Self::DASH.0 / 2.,
            top + (Self::CHIP - Self::DASH.1) / 2.,
            Self::DASH.0,
            Self::DASH.1,
        );
        canvas.rect(dash, ink(Self::DASH_INK), factor);
        if lines > 0 {
            canvas.rect(
                area(24. - half, body - 4., half * 2. - 48., 1.),
                ink(Self::HAIRLINE),
                0.,
            );
        }
        Self::columns(canvas, captions, area, factor, half, body, alpha);
    }

    fn columns(
        canvas: &mut Overlay,
        captions: &Captions,
        area: impl Fn(f32, f32, f32, f32) -> Bounds,
        factor: f32,
        half: f32,
        body: f32,
        alpha: f32,
    ) {
        let ink = |color| Captions::ink(Self::sheer(color, alpha));
        let row = Self::SCORER * 1.2 + 5.;
        let top = body - 22. - Self::CHIP;
        for (i, side) in captions.sides.iter().enumerate() {
            let home = i == 0;
            let edge = half - Self::CORNER;
            canvas.rect(
                area(if home { -edge } else { 0. }, 0., edge, Self::BAND),
                ink(side.shirt),
                0.,
            );
            let middle = Self::DASH.0 * 0.5 + 9.;
            let chip = area(
                if home { -middle - Self::CHIP } else { middle },
                top,
                Self::CHIP,
                Self::CHIP,
            );
            canvas.rect(chip, ink(side.shirt), 8. * factor);
            canvas.stroke(chip, ink(Self::PLATE_EDGE), 8. * factor, factor);
            canvas.fit(
                chip,
                &side.goals,
                Letter::new(Self::DIGITS * factor, ink(side.ink)),
            );
            let offset = middle + Self::CHIP + Self::BESIDE;
            let align = if home { Align::Right } else { Align::Left };
            let club = area(
                if home { 24. - half } else { offset },
                top,
                half - 24. - offset,
                Self::CHIP,
            );
            canvas.fit(
                club,
                &side.club,
                Letter::new(Self::CLUB * factor, ink(Self::INK)).align(align),
            );
            let bounds = |n: usize| {
                area(
                    if home { 24. - half } else { 9. },
                    body + 15. + n as f32 * row,
                    half - 33.,
                    row - 5.,
                )
            };
            for (n, line) in side.scorers.iter().take(Self::MOST).enumerate() {
                canvas.fit(
                    bounds(n),
                    line,
                    Letter::new(Self::SCORER * factor, ink(Self::INK_SOFT)).align(align),
                );
            }
            if side.scorers.len() > Self::MOST {
                let rest = format!("+{}", side.scorers.len() - Self::MOST);
                canvas.fit(
                    bounds(Self::MOST),
                    &rest,
                    Letter::new(Self::SCORER * factor, ink(Self::INK_MUTED)).align(align),
                );
            }
        }
    }

    pub(super) fn scorers(config: &ViewerConfig) -> (Vec<String>, Vec<String>) {
        let mut home = Vec::new();
        let mut away = Vec::new();
        for goal in &config.goals {
            let Some(player) = config
                .players
                .iter()
                .find(|player| player.id == goal.player_id)
            else {
                continue;
            };
            let minute = Self::minute(goal.time, config.match_time_ms);
            let own = if goal.is_auto_goal { " (OG)" } else { "" };
            let line = format!("{} {minute}'{own}", player.last_name);
            if config.goal_belongs_to_home(goal) {
                home.push(line);
            } else {
                away.push(line);
            }
        }
        (home, away)
    }

    /// Which minute of ninety a goal landed in.
    ///
    /// ⚠ **The page's arithmetic, deliberately** — the same truncating
    /// `time × 90 / duration` its own scoreboard prints above the canvas. The
    /// two are on one screen together, and a goal that read 45' up there and
    /// 46' down here would be two goals to anybody comparing them. A document
    /// claiming no duration has no minutes in it either.
    fn minute(time: f64, match_time_ms: f64) -> u32 {
        if match_time_ms <= 0.0 {
            return 0;
        }
        (time * 90.0 / match_time_ms) as u32
    }

    /// A resting colour at `weight` of its own strength.
    ///
    /// On the card rather than on either marker: the ink, the ground and the
    /// chips' shared edge all fade by the same rule, and the edge has no node
    /// of its own to be kept on.
    fn sheer(rest: Color, weight: f32) -> Color {
        rest.with_alpha(rest.alpha * weight)
    }

    /// Whether there is a card on the screen at all.
    pub fn showing(&self) -> bool {
        self.weight > Self::NOTHING
    }

    /// The ramp, with no corner at either end: a linear one lets go the instant
    /// it starts and then stops dead, and the eye reads both as the card
    /// stepping rather than coming up.
    fn ease(weight: f32) -> f32 {
        let weight = weight.clamp(0.0, 1.0);
        weight * weight * (3.0 - 2.0 * weight)
    }
}

/// What the bug and the card say is a fact about the match rather than about the
/// interface, so both can be asked without a screen to draw on.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::config::{GoalInfo, PlayerInfo};

    fn player(id: u32, is_home: bool) -> PlayerInfo {
        PlayerInfo {
            id,
            shirt_number: 9,
            first_name: "Jay-Jay".to_string(),
            last_name: "Okocha".to_string(),
            position: "ST".to_string(),
            is_home,
            starting: true,
            skin: 0,
            hair: 0,
            eyes: 0,
            photo: None,
            face: None,
        }
    }

    fn goal(player_id: u32, time: f64, is_auto_goal: bool) -> GoalInfo {
        GoalInfo {
            player_id,
            time,
            is_auto_goal,
        }
    }

    /// One forward a side, and the goals they scored between them.
    #[test]
    fn cards_fit_long_names_and_release_after_full_time() {
        use crate::render::{Squad, View};
        let mut people = Vec::new();
        for n in 0..40 {
            let mut p = player(n + 1, n < 20);
            p.starting = n % 20 < 11;
            p.last_name = "Van den Berg Montenegro da Silva".to_owned();
            people.push(p);
        }
        let mut config = ViewerConfig::of_players(people);
        config.lineup = true;
        config.home_name = "Club Internacional de Futebol Universitario".into();
        config.away_name = "Sporting Club de Montevideo".into();
        config.match_time_ms = 5_400_000.;
        config.goals = vec![goal(1, 1000., false), goal(2, 2000., true)];
        let mut replay = Recording::new(Playback::new(config.match_time_ms));
        replay.loader.ready = true;
        let squad = Squad::default();
        for (w, h) in [(320, 640), (568, 280), (1920, 1080)] {
            let mut view = View::new(&config);
            let mut cards = Captions::new(&config);
            let mut canvas = Overlay::default();
            let size = Vec2::new(w as f32, h as f32);
            canvas.begin(size, w, h);
            view.hold(0., &mut replay, true, &squad);
            cards.over(&mut canvas, &config, &view, &squad, &replay);
            assert!(canvas.boxes().count() > 500);
            assert!(canvas.boxes().all(|b| b.x >= 0.
                && b.y >= 0.
                && b.x + b.w <= size.x + 0.01
                && b.y + b.h <= size.y + 0.01));
            view = View::default();
            replay.playback.seek_to(0.49999);
            cards.advance(0., &config, &replay);
            assert!(cards.clock.starts_with("44:59"));
            replay.playback.seek_to(0.5);
            cards.advance(0., &config, &replay);
            assert!(cards.clock.starts_with("0:00"));
            replay.playback.seek_to(1.);
            cards.advance(0., &config, &replay);
            assert!(cards.card.showing());
            assert_eq!(cards.score, ["1", "1"]);
            assert!(cards.sides[1].scorers[0].ends_with("(OG)"));
            canvas.begin(size, w, h);
            cards.under(&mut canvas, &config, &view, &squad, &mut replay, false);
            cards.over(&mut canvas, &config, &view, &squad, &replay);
            assert!(canvas.boxes().all(|b| b.x >= 0.
                && b.y >= 0.
                && b.x + b.w <= size.x + 0.01
                && b.y + b.h <= size.y + 0.01));
            replay.playback.toggle();
            cards.advance(0., &config, &replay);
            assert!(!cards.card.showing());
            assert_eq!(cards.score, ["0", "0"]);
            canvas.begin(size, w, h);
            cards.over(&mut canvas, &config, &view, &squad, &replay);
            assert!(canvas.boxes().all(|b| b.x >= 0. && b.x + b.w <= size.x));
            replay.playback.end_frame();
            replay.playback.playing = false;
        }
    }

    fn fixture(goals: Vec<GoalInfo>) -> ViewerConfig {
        let mut config = ViewerConfig::of_players(vec![player(1, true), player(2, false)]);
        config.goals = goals;
        config
    }

    /// The bug counts what the playhead has reached and nothing in front of
    /// it: a replay stopped in the fortieth minute does not know about the
    /// eighty-ninth, which is the whole difference between this and the
    /// full-time score printed above the canvas.
    #[test]
    fn the_score_is_the_one_at_the_playhead() {
        let config = fixture(vec![
            goal(1, 10_000.0, false),
            goal(2, 20_000.0, false),
            goal(1, 80_000.0, false),
        ]);
        assert_eq!(Scoreboard::tally(&config, 0.0), (0, 0));
        assert_eq!(Scoreboard::tally(&config, 10_000.0), (1, 0));
        assert_eq!(Scoreboard::tally(&config, 19_999.0), (1, 0));
        assert_eq!(Scoreboard::tally(&config, 20_000.0), (1, 1));
        assert_eq!(Scoreboard::tally(&config, 900_000.0), (2, 1));
    }

    /// An own goal counts for the other side, which is the one rule about a
    /// score that a list of scorers cannot be read off directly. Owned by
    /// `ViewerConfig::goal_belongs_to_home` and asked here so the bug and the
    /// celebration can never disagree about who is winning.
    #[test]
    fn an_own_goal_counts_for_the_side_it_was_scored_against() {
        let config = fixture(vec![goal(1, 10_000.0, true)]);
        assert_eq!(Scoreboard::tally(&config, 10_000.0), (0, 1));
    }

    /// The flash starts on the plate's own ink and ends on the club's, and
    /// comes all the way back — a figure that finished celebrating has to be
    /// the same colour as one that never started, or the plate is a different
    /// colour after every goal.
    #[test]
    fn the_flash_returns_the_figure_to_the_plates_own_ink() {
        let club = Color::srgb(0.0, 0.19, 0.49);
        assert_eq!(Scoreboard::mix(Scoreboard::INK, club, 0.0), Scoreboard::INK);
        assert_eq!(
            Scoreboard::mix(Scoreboard::INK, club, 1.0),
            club,
            "a goal did not light the figure"
        );
        let midway = Scoreboard::mix(Scoreboard::INK, club, 0.5);
        assert_ne!(midway, Scoreboard::INK);
        assert_ne!(midway, club, "the flash is a switch rather than a fade");
    }

    /// The same squad, with names worth telling apart.
    fn named(id: u32, is_home: bool, last_name: &str) -> PlayerInfo {
        PlayerInfo {
            last_name: last_name.to_string(),
            ..player(id, is_home)
        }
    }

    /// A fixture with a length to it, which [`Scoreboard::tally`] never needs
    /// and every minute on the card is measured against.
    fn played(players: Vec<PlayerInfo>, goals: Vec<GoalInfo>) -> ViewerConfig {
        let mut config = ViewerConfig::of_players(players);
        config.match_time_ms = 5_400_000.0;
        config.goals = goals;
        config
    }

    /// A scorer is his name and the minute, in the order the page above the
    /// canvas prints the same two.
    #[test]
    fn a_scorer_is_his_name_and_the_minute() {
        let config = played(
            vec![named(1, true, "Okocha"), named(2, false, "Vieri")],
            vec![goal(1, 1_350_000.0, false), goal(2, 4_050_000.0, false)],
        );
        let (home, away) = FullTime::scorers(&config);
        assert_eq!(home, vec!["Okocha 22'".to_string()]);
        assert_eq!(away, vec!["Vieri 67'".to_string()]);
    }

    /// An own goal is listed under the side it was scored FOR — the one rule
    /// on the card that a list of scorers cannot be read off directly, and the
    /// same one the bug's tally keeps.
    #[test]
    fn an_own_goal_is_listed_under_the_side_it_was_scored_for() {
        let config = played(
            vec![named(1, true, "Okocha"), named(2, false, "Vieri")],
            vec![goal(2, 2_700_000.0, true)],
        );
        let (home, away) = FullTime::scorers(&config);
        assert_eq!(home, vec!["Vieri 45' (OG)".to_string()]);
        assert!(away.is_empty(), "the man's own side was credited: {away:?}");
    }

    /// **Why the bug and the card are one module.** The digits on the card come
    /// off the bug's tally and the names off the goal list, and the two walking
    /// apart would be a card reading 2 over one scorer.
    #[test]
    fn the_card_lists_as_many_scorers_as_it_shows_goals() {
        let config = played(
            vec![
                named(1, true, "Okocha"),
                named(2, true, "Shevchenko"),
                named(3, false, "Vieri"),
            ],
            vec![
                goal(1, 600_000.0, false),
                goal(3, 1_200_000.0, false),
                goal(2, 4_800_000.0, false),
                goal(2, 5_000_000.0, true),
            ],
        );
        let (home_goals, away_goals) = Scoreboard::tally(&config, f64::INFINITY);
        let (home, away) = FullTime::scorers(&config);
        assert_eq!((home_goals, away_goals), (2, 2));
        assert_eq!(
            (home_goals as usize, away_goals as usize),
            (home.len(), away.len()),
            "the card would have shown {home_goals}-{away_goals} over {home:?} and {away:?}"
        );
    }

    /// The minute is the PAGE's, down to the truncation. The two scoreboards
    /// are on one screen together and a goal that read 45' above the canvas and
    /// 46' below it would be two goals to anybody comparing them.
    #[test]
    fn the_minute_is_the_one_the_page_prints() {
        let full = 5_400_000.0;
        assert_eq!(FullTime::minute(0.0, full), 0);
        assert_eq!(FullTime::minute(full * 0.5, full), 45);
        assert_eq!(FullTime::minute(full, full), 90);
        // Truncated rather than rounded, which is what the page's own integer
        // division does: the 44th minute is not yet the 45th.
        assert_eq!(FullTime::minute(full * 0.499, full), 44);
        // And a document claiming no duration has no minutes in it either.
        assert_eq!(FullTime::minute(1_000.0, 0.0), 0);
    }

    /// The card opens closed and settles open, and never goes back down on its
    /// way — with no corner at either end, which is the difference between a
    /// panel coming up and one being switched on.
    #[test]
    fn the_card_comes_up_without_a_step_at_either_end() {
        assert_eq!(FullTime::ease(0.0), 0.0);
        assert_eq!(FullTime::ease(1.0), 1.0);

        let mut previous = 0.0;
        for step in 1..=20 {
            let shown = FullTime::ease(step as f32 / 20.0);
            assert!(
                shown >= previous,
                "the card went back down: {previous} then {shown}"
            );
            previous = shown;
        }

        assert!(FullTime::ease(0.05) < 0.05, "the card stepped off nothing");
        assert!(FullTime::ease(0.95) > 0.95, "the card stopped dead");
    }

    /// Nothing on the card is drawn before it comes up, and everything is at
    /// its own colour once it has — including the scrim, which is translucent
    /// at rest and would black the pitch out if a fade ended anywhere else.
    #[test]
    fn the_fade_ends_on_the_colour_it_started_from() {
        // In sRGB on both sides: a fade is a write to the alpha channel, and
        // `Color::WHITE` is a linear one, so a round trip through the space the
        // fade works in is the only comparison that means anything.
        for rest in [FullTime::SCRIM, FullTime::PANEL, Color::WHITE] {
            assert_eq!(FullTime::sheer(rest, 1.0), rest);
            assert_eq!(FullTime::sheer(rest, 0.0).alpha, 0.0);
            assert!(FullTime::sheer(rest, 0.5).alpha < rest.alpha);
        }
    }
}
