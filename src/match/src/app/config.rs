use serde::Deserialize;

/// Everything the match page already knows and the viewer would otherwise have
/// to re-derive: which recording to stream, who is on the pitch, and in which
/// colours. Handed over as a JSON document when the page starts the viewer.
#[derive(Deserialize)]
pub struct ViewerConfig {
    /// CSS selector of the canvas element to render into.
    pub canvas: String,
    /// Prefix shared by the recording endpoints, e.g. `/api/match/1234`.
    pub api_base: String,
    /// Full-time timestamp of the recording, in milliseconds.
    pub match_time_ms: f64,
    pub home: TeamColors,
    pub away: TeamColors,
    /// **What the two sides are called**, already resolved by the page — a
    /// club's name for a league fixture, a country's for an international one.
    ///
    /// The men on the pitch are named off [`Self::players`]; these are the only
    /// thing in the document that names the TEAMS, and until they existed the
    /// viewer could only say which side something belonged to in shirt colour.
    ///
    /// Empty on a document written before there was one, which reads as the two
    /// colours on their own: the score bug and the full-time card simply have
    /// no name to set.
    #[serde(default)]
    pub home_name: String,
    #[serde(default)]
    pub away_name: String,
    pub players: Vec<PlayerInfo>,
    #[serde(default)]
    pub goals: Vec<GoalInfo>,
    /// The near misses the match kept — two or three a side at most, each with
    /// a clip behind it in the recording. Absent on a document written before
    /// chances were recorded, which reads as a match of goals and grey.
    #[serde(default)]
    pub chances: Vec<ChanceInfo>,
    /// Every change either side made, each with a clip of its own in the
    /// recording — the twelve seconds the match stops for while one man walks
    /// off and another walks on. Absent on a document written before
    /// substitutions were played out, which reads as a match nobody changed.
    #[serde(default)]
    pub substitutions: Vec<SubstitutionInfo>,
    /// Display strings, already translated by the page. Keeping them on this
    /// side of the boundary is what lets the viewer stay free of i18n.
    #[serde(default)]
    pub labels: ViewerLabels,
    /// **The ground this was played at** — how much of one there is, and how
    /// many came to it.
    ///
    /// Absent on a document written before the stands answered to the
    /// fixture, which reads as a full-size ground with an ordinary gate in
    /// it: exactly the stadium every match used to be played in.
    #[serde(default)]
    pub venue: VenueInfo,
    /// Turns on the engine-facing overlays the `.dev/match` harness needs:
    /// per-player state names, a playback-speed control and a live readout of
    /// the ball's engine coordinates. Off for the game itself, where none of
    /// that means anything to a player.
    #[serde(default)]
    pub debug: bool,
    /// Turns on the frame-cost readout — the console line every two seconds
    /// and the strip on the transport bar — and nothing else.
    ///
    /// Separate from [`Self::debug`] because the two answer to different
    /// people. `debug` is for whoever is working on the ENGINE: it names every
    /// player's state, offers a playback-speed control and prints the ball's
    /// coordinates in game units, none of which means anything to somebody
    /// watching a match. This is for whoever is working on the FRAME, and the
    /// question it answers — "where is the time going on the machine that is
    /// slow" — can only be answered on the machine that is slow, which is
    /// somebody's own computer running the real game.
    ///
    /// Reachable as `?perf=1` on the match page. It had to be added: the cost
    /// readout was gated on `debug`, `debug` is set only by the `.dev/match`
    /// harness, and so a frame could not be attributed anywhere a user was
    /// ever going to be. `debug` implies it — see [`Self::instrumented`].
    #[serde(default)]
    pub perf: bool,
    /// Forces the finest grain the twenty-two are cut at, overriding what the
    /// machine was measured to deserve: `"full"`, `"spare"` or `"far"`. A man
    /// far from the camera is still cut coarser than this; `"far"` cuts every
    /// man at the coarsest.
    ///
    /// Absent means the tier decides, which is the answer in the game — see
    /// [`Grain`](crate::players::body::Grain). This exists because the
    /// decision cannot otherwise be CHECKED. The coarse figure is only ever
    /// built on a machine slow enough to need it, so nobody on a desktop with
    /// a card in it can look at what it draws, and the person best placed to
    /// say whether a replay is fast enough — the one watching it — had no way
    /// to try the other answer and compare.
    ///
    /// Reachable as `?grain=spare` on the match page, alongside `?perf=1`.
    #[serde(default)]
    pub grain: Option<String>,
    /// Forces what kind of machine this is taken to be: `"handheld"` or
    /// `"roomy"`. Absent means the viewer works it out — see
    /// [`Footprint`](crate::app::quality::Footprint).
    ///
    /// This one is a diagnostic before it is a preference. The failure it was
    /// added for — a phone that reloads the tab instead of opening the match —
    /// produces no console, no error page and no stack: the renderer process
    /// is killed and the browser simply starts again. There is nothing to read
    /// afterwards, so the only way to find out which part of the scene was too
    /// big is to be able to build the scene both ways from the address bar of
    /// the device that is failing.
    #[serde(default)]
    pub device: Option<String>,
    /// **How much crowd to build**: `"off"`, `"handheld"` or `"full"`. Absent
    /// means the footprint decides — see
    /// [`Throng::of`](crate::scene::crowd::Throng::of).
    ///
    /// The first of four knobs that exist for one purpose: BISECTION on a
    /// device with no console. A tab that is killed for its memory leaves
    /// nothing behind — no stack, no error, no error page — so the only way to
    /// find out which part of the scene was too big is to be able to take the
    /// parts out one at a time from the address bar of the phone that is
    /// failing, and see which one lets the match open. The crowd is first
    /// because it is computed to be some 88% of the scene's GPU bytes.
    ///
    /// Reachable as `?crowd=off`.
    #[serde(default)]
    pub crowd: Option<String>,
    /// **Whether the twenty-two are built at all**: `"off"` leaves the pitch
    /// empty. Second bisection knob, and the second largest thing in the
    /// scene once the faces are counted.
    ///
    /// It is not a watchable replay and is not meant to be one. What it
    /// answers is whether the stadium ALONE fits, which is the question a tab
    /// that dies during the squad's first frame is asking.
    ///
    /// Reachable as `?squad=off`.
    #[serde(default)]
    pub squad: Option<String>,
    /// **How many megapixels the replay may be drawn into**, overriding what
    /// the footprint would spend — see
    /// [`Stage::budget`](crate::app::stage::Stage::budget). Third bisection
    /// knob, and the one that moves the render attachments, which are the
    /// largest allocation in the scene that is not geometry.
    ///
    /// Reachable as `?stage=1.3`.
    #[serde(default)]
    pub stage: Option<f32>,
    /// **How many chunks of the recording to keep in flight ahead of the
    /// playhead**, overriding what the footprint would read — see
    /// [`ChunkLoader`](crate::recording::loader::ChunkLoader). Fourth
    /// bisection knob, and the only one that matters on a FULL recording,
    /// where a chunk is 4.4 MB of JSON and three of them are parsed at once.
    ///
    /// Reachable as `?readahead=1`.
    #[serde(default)]
    pub readahead: Option<usize>,
    /// Whether to walk the two teams out before the replay starts — the line
    /// on the touchline, and the camera that goes down it. See
    /// [`Lineup`](crate::broadcast::lineup::Lineup).
    ///
    /// Absent means yes: every match gets its line-up, and a document written
    /// before there was one gets it too. The `.dev/match` harness is the only
    /// caller that ever turns it off, because fifteen seconds of ceremony in
    /// front of every run of a screenshot loop is fifteen seconds of ceremony.
    #[serde(default = "ViewerConfig::walked_out")]
    pub lineup: bool,
    /// The most frames a second the replay will draw. Zero means uncapped —
    /// the browser's own refresh rate is then the only ceiling.
    ///
    /// Absent means a hundred and twenty, which is the product's answer: a
    /// high-refresh panel keeps the extra smoothness of motion up to twice a
    /// broadcast frame rate, and the 240 Hz class stops burning double that
    /// again on pictures nobody can tell apart — which on a laptop is the
    /// fan coming on for a replay. A 60 Hz display never sees the cap at
    /// all; its own refresh is the tighter ceiling. The `.dev/match` harness
    /// passes zero, because it is the measuring instrument and a capped
    /// instrument reads the cap instead of the scene.
    #[serde(default = "ViewerConfig::high_refresh")]
    pub fps_cap: f32,
}

#[derive(Deserialize)]
#[serde(default)]
pub struct ViewerLabels {
    pub first_half: String,
    pub second_half: String,
    pub loading: String,
    pub no_recording: String,
    /// What the card the replay ends on is headed with — see
    /// [`FullTime`](crate::ui::scoreboard::FullTime). The same string the page
    /// above the canvas puts over its own result, so the two read as one
    /// scoreboard rather than as two.
    pub full_time: String,
    /// …and what the bench is headed with on the team sheet the walk-out is
    /// watched over — see [`TeamSheet`](crate::ui::teamsheet::TeamSheet). The
    /// eleven above it need no heading: the club's own name is theirs.
    pub substitutes: String,
}

impl Default for ViewerLabels {
    fn default() -> Self {
        ViewerLabels {
            first_half: "1st".to_string(),
            second_half: "2nd".to_string(),
            loading: "Loading match…".to_string(),
            no_recording: "Nothing was recorded in this match".to_string(),
            full_time: "Full Time".to_string(),
            substitutes: "Substitutes".to_string(),
        }
    }
}

/// The ground, as the four facts that decide what is built round the pitch.
///
/// Every one of them is a FACT about the fixture rather than a decision about
/// the scene: how big a stand that comes to is
/// [`Stature`](crate::scene::crowd::Stature)'s to say, on this side, where the
/// stand is. The page that serves the document cannot know how many rows of
/// concrete a twelve-thousand-seat ground is, and should not have to.
#[derive(Deserialize)]
#[serde(default)]
pub struct VenueInfo {
    /// Stable catalogue ID (1..=20), assigned from the home team's immutable ID.
    /// Zero or an unknown ID keeps the legacy pitch for older replay documents.
    pub field_style: u8,
    /// What the home club's ground holds. Never zero in the game — the
    /// simulator seeds a capacity for every club that has no recorded one —
    /// but zero is read here as "nobody said" and falls back to a full-size
    /// stadium.
    pub capacity: u32,
    /// What it typically draws. Zero where nobody has ever counted, which is
    /// read as an ordinary gate rather than as an empty ground.
    pub attendance: u32,
    /// World reputation of the side whose ground it is, on the simulator's
    /// 0..10_000 scale.
    pub reputation: u16,
    /// …and of the side visiting it.
    ///
    /// Who is coming is half of what decides whether a ground fills. Nobody
    /// buys a ticket to watch the home team in the abstract, and the same
    /// stand is three quarters empty for a midweek game against the bottom
    /// club and full for the one that matters.
    pub visitor: u16,
    /// Whether this is an age-restricted fixture. A club's under-18s play at
    /// the training ground whoever their parent club is, and Manchester
    /// United's youth team does not fill Old Trafford.
    pub youth: bool,
}

impl Default for VenueInfo {
    /// A great ground, comfortably full — which is what the viewer built for
    /// every match before there was anything to say about the venue, and so
    /// what a document written before this field gets.
    fn default() -> Self {
        VenueInfo {
            field_style: 0,
            capacity: 60_000,
            attendance: 50_000,
            reputation: 10_000,
            visitor: 10_000,
            youth: false,
        }
    }
}

impl ViewerConfig {
    /// The default for [`Self::lineup`], which serde wants as a function.
    fn walked_out() -> bool {
        true
    }

    fn high_refresh() -> f32 {
        120.0
    }

    /// Whether the frame-cost readout is on. See [`Self::perf`] for why the
    /// engine's overlay implies the frame's and not the other way round.
    pub fn instrumented(&self) -> bool {
        self.debug || self.perf
    }

    /// Whether the page asked for an empty pitch — see [`Self::squad`].
    ///
    /// Read in two places that are a long way apart, so the string test is
    /// written once: the spawn that would build the bodies, and
    /// [`Bringup`](crate::app::bringup::Bringup), which would otherwise hold
    /// the loading overlay forever waiting for a squad that is never coming.
    pub fn squad_is_off(&self) -> bool {
        self.squad.as_deref() == Some("off")
    }

    pub fn metadata_url(&self) -> String {
        format!("{}/metadata", self.api_base)
    }

    pub fn chunk_url(&self, index: usize) -> String {
        format!("{}/chunk/{}", self.api_base, index)
    }

    /// True when the goal was scored by the home side — an own goal counts for
    /// the opposing team, same rule the scoreboard uses.
    pub fn goal_belongs_to_home(&self, goal: &GoalInfo) -> bool {
        let scorer_is_home = self
            .players
            .iter()
            .find(|p| p.id == goal.player_id)
            .is_some_and(|p| p.is_home);
        scorer_is_home != goal.is_auto_goal
    }

    /// True when the home side created the chance. No own-goal twist here: a
    /// chance belongs to whoever struck the ball, and nobody attacks their own
    /// net on purpose.
    pub fn chance_belongs_to_home(&self, chance: &ChanceInfo) -> bool {
        self.players
            .iter()
            .find(|p| p.id == chance.player_id)
            .is_some_and(|p| p.is_home)
    }

    /// True when it was the home side that made the change. Read off the man
    /// coming ON — he is the one the document is guaranteed to carry, because
    /// a substitute who never played is still in the squad list.
    pub fn substitution_belongs_to_home(&self, change: &SubstitutionInfo) -> bool {
        self.players
            .iter()
            .find(|p| p.id == change.player_in_id)
            .is_some_and(|p| p.is_home)
    }
}

#[derive(Deserialize)]
pub struct TeamColors {
    pub background: String,
    pub foreground: String,
}

/// Encoded sRGB channels and linear alpha, as supplied by the page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    pub(crate) fn hex(input: &str) -> Option<Self> {
        let digits = input.strip_prefix('#').unwrap_or(input);
        let width = match digits.len() {
            3 | 4 => 1,
            6 | 8 => 2,
            _ => return None,
        };
        let mut channels = [255; 4];
        for (out, chunk) in channels
            .iter_mut()
            .zip(digits.as_bytes().chunks_exact(width))
        {
            let high = (chunk[0] as char).to_digit(16)?;
            let low = (chunk[width - 1] as char).to_digit(16)?;
            *out = (high * 16 + low) as u8;
        }
        Some(Self(channels))
    }
}

impl TeamColors {
    pub fn background_color<C: From<Rgba>>(&self, fallback: C) -> C {
        Rgba::hex(&self.background).map(C::from).unwrap_or(fallback)
    }

    pub fn foreground_color<C: From<Rgba>>(&self, fallback: C) -> C {
        Rgba::hex(&self.foreground).map(C::from).unwrap_or(fallback)
    }
}

#[derive(Deserialize)]
pub struct PlayerInfo {
    pub id: u32,
    pub shirt_number: u8,
    /// Older match documents only supplied the surname.
    #[serde(default)]
    pub first_name: String,
    pub last_name: String,
    pub position: String,
    pub is_home: bool,
    /// **Whether he was on the team sheet rather than the bench.**
    ///
    /// Only the eleven walk out before kick-off, and the recording cannot say
    /// which eleven those were: on a goals-only recording a starter who came
    /// off before the first goal has no track in the document at all, and a
    /// substitute who came on before it has one that opens at the same instant
    /// as everybody else's. Absent on a document written before there was a
    /// line-up, which [`Lineup`](crate::broadcast::lineup::Lineup) reads as
    /// "take the first eleven of each side" — the order both producers write
    /// them in.
    #[serde(default)]
    pub starting: bool,
    /// What he looks like: indices into `shared::Palette`'s three tables,
    /// decided from his nationality by the page that served this document.
    ///
    /// The viewer used to cut a complexion out of a hash of the player id,
    /// which put five tones through every squad in the world regardless of
    /// where its players were from — and gave the same man a different face
    /// here and on his profile page. It is not something this side can work
    /// out: it needs the country table, which never crosses into the browser.
    /// Defaulted only so a malformed document still fields a team.
    #[serde(default)]
    pub skin: u8,
    #[serde(default)]
    pub hair: u8,
    #[serde(default)]
    pub eyes: u8,
    /// Where his PHOTOGRAPH is, for the players who have one — the same head
    /// shot his profile page shows, which the viewer fetches once the match is
    /// on screen and lays over the front of his skull (see
    /// [`crate::players::portrait`]). Absent for a regen, who has never been
    /// photographed by anybody.
    #[serde(default)]
    pub photo: Option<String>,
    /// …and the DRAWN portrait, which every player has: the head his profile
    /// page shows when there is no photograph of him, asked for as a cutout.
    /// Tried when the photograph is missing or cannot be read.
    ///
    /// Whole URLs rather than ids to look up, so where this game keeps its
    /// pictures stays a decision of the page that serves it. Both absent is a
    /// legal document: the face this crate paints itself is what a player
    /// wears until something better arrives, and it is a face already.
    #[serde(default)]
    pub face: Option<String>,
}

impl PlayerInfo {
    pub fn is_goalkeeper(&self) -> bool {
        self.position == "GK"
    }
}

#[derive(Deserialize)]
pub struct GoalInfo {
    pub player_id: u32,
    pub time: f64,
    #[serde(default)]
    pub is_auto_goal: bool,
}

#[derive(Deserialize)]
pub struct ChanceInfo {
    pub player_id: u32,
    pub time: f64,
}

#[derive(Deserialize)]
pub struct SubstitutionInfo {
    pub player_in_id: u32,
    /// And the man he replaced. **Nothing is ever pointed at him** — the shot
    /// is of the substitute, from his face round to the name on his back and
    /// then out onto the pitch behind him.
    ///
    /// [`ChangeoverShot`](crate::broadcast::changeover::ChangeoverShot) wants
    /// him anyway, to leave him OUT of the sight-line test: he and the man
    /// replacing him are the only bodies on the ground that move while a change
    /// is being played out, and a lens that gave way to them would lurch
    /// through somebody else's close-up. Zero on a document written before the
    /// recording carried him, which costs the shot nothing.
    #[serde(default)]
    pub player_out_id: u32,
    pub time: f64,
    /// How long the match stopped for while this change was played out, in
    /// ms — the engine's window closes on the tick the last man reaches his
    /// slot, so it is nine or ten seconds for an ordinary change and nearly
    /// twice that when somebody has the width of the pitch to cross.
    ///
    /// [`ChangeoverShot`](crate::broadcast::changeover::ChangeoverShot) holds
    /// its pitch-side camera for exactly this long. Zero on a document written
    /// before the change was played out at all, which the shot reads as "use
    /// your own constant".
    #[serde(default)]
    pub break_ms: u64,
}

#[cfg(test)]
impl ViewerConfig {
    /// A document with nothing in it but a squad — what the parts of the
    /// viewer that only ever read the team sheets are checked against.
    pub fn of_players(players: Vec<PlayerInfo>) -> ViewerConfig {
        ViewerConfig {
            canvas: String::new(),
            api_base: String::new(),
            match_time_ms: 0.0,
            home: TeamColors {
                background: "#ffffff".to_string(),
                foreground: "#000000".to_string(),
            },
            away: TeamColors {
                background: "#000000".to_string(),
                foreground: "#ffffff".to_string(),
            },
            home_name: String::new(),
            away_name: String::new(),
            players,
            goals: Vec::new(),
            chances: Vec::new(),
            substitutions: Vec::new(),
            labels: ViewerLabels::default(),
            venue: VenueInfo::default(),
            debug: false,
            perf: false,
            grain: None,
            device: None,
            crowd: None,
            squad: None,
            stage: None,
            readahead: None,
            lineup: true,
            fps_cap: Self::high_refresh(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Rgba, ViewerConfig};
    use serde_json::{from_value, json};

    #[test]
    fn legacy_fixture_uses_defaults_and_accepts_short_colors() {
        let config: ViewerConfig = from_value(json!({
            "canvas": "#match", "api_base": "/api/match/7", "match_time_ms": 90_000,
            "home": {"background": "#0ac", "foreground": "FfF8"},
            "away": {"background": "123456", "foreground": "#01aB23Cd"},
            "players": [{"id": 8, "shirt_number": 1, "last_name": "Петров",
                         "position": "GK", "is_home": true}]
        }))
        .unwrap();
        let fallback = Rgba([0; 4]);
        assert_eq!(
            config.home.background_color(fallback),
            Rgba([0, 170, 204, 255])
        );
        assert_eq!(
            config.home.foreground_color(fallback),
            Rgba([255, 255, 255, 136])
        );
        assert_eq!(
            config.away.background_color(fallback),
            Rgba([18, 52, 86, 255])
        );
        assert_eq!(
            config.away.foreground_color(fallback),
            Rgba([1, 171, 35, 205])
        );
        assert!(config.players[0].is_goalkeeper());
        assert!(config.players[0].first_name.is_empty());
        assert!(config.lineup && !config.instrumented());
        assert_eq!(config.fps_cap, 120.0);
        assert!(config.substitutions.is_empty());
        assert_eq!(config.venue.attendance, 50_000);
        assert_eq!(config.chunk_url(3), "/api/match/7/chunk/3");
        assert_eq!(config.metadata_url(), "/api/match/7/metadata");
    }

    #[test]
    fn current_fixture_keeps_localization_team_identity_and_overrides() {
        let config: ViewerConfig = from_value(json!({
            "canvas": "#pitch", "api_base": "/api/match/5", "match_time_ms": 1234.5,
            "home": {"background": "#f0zz", "foreground": "#λ21"},
            "away": {"background": "", "foreground": "##fff"},
            "labels": {"first_half": "I"}, "venue": {"field_style": 19},
            "fps_cap": 0, "lineup": false, "perf": true, "squad": "off",
            "players": [{"id": 1, "shirt_number": 4, "first_name": "João",
                "last_name": "Silva", "position": "DC", "is_home": true,
                "skin": 8, "starting": true, "photo": "/picture/1"}],
            "goals": [{"player_id": 1, "time": 123, "is_auto_goal": true}],
            "chances": [{"player_id": 1, "time": 234}],
            "substitutions": [{"player_in_id": 1, "time": 56, "break_ms": 8100}]
        }))
        .unwrap();
        assert_eq!(config.labels.first_half, "I");
        assert_eq!(config.labels.second_half, "2nd");
        assert_eq!(config.venue.field_style, 19);
        assert!(!config.lineup && config.instrumented() && config.squad_is_off());
        assert_eq!(config.fps_cap, 0.0);
        assert!(!config.goal_belongs_to_home(&config.goals[0]));
        assert!(config.chance_belongs_to_home(&config.chances[0]));
        assert!(config.substitution_belongs_to_home(&config.substitutions[0]));
        assert_eq!(config.substitutions[0].break_ms, 8100);
        assert_eq!(config.players[0].photo.as_deref(), Some("/picture/1"));
        for colors in [&config.home, &config.away] {
            let fallback = Rgba([5, 6, 7, 255]);
            assert_eq!(colors.background_color(fallback), fallback);
            assert_eq!(colors.foreground_color(fallback), fallback);
        }
    }
}
