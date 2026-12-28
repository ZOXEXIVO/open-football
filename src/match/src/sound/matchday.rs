//! The player: what the ball does, turned into what it sounds like.
//!
//! # Only the two ends of a pass
//!
//! A footballer touches the ball about fourteen times a minute and almost all
//! of those touches are him carrying it — the knocks that take a dribble up
//! the pitch. Played, they are a rattle under the whole match, and they were
//! reported as exactly that. **A move has two moments worth hearing: the ball
//! being sent, and the ball arriving.** Everything in between is a man
//! running with it, and it is silent here.
//!
//! # How the two are told apart
//!
//! Not by how hard the ball was hit — a dribble knocked into space and a short
//! pass leave the boot at the same speed, and no threshold separates them. By
//! **who ends up with it**, which is a different question and one the viewer
//! can simply look up: the whole recording is already in memory, so where the
//! ball and a given player will be in three quarters of a second is a read
//! rather than a guess. That is [`Soundtrack::keeps_it`], and it answers both
//! halves at once:
//!
//! - a contact after which the striker **still has the ball** is a dribble
//!   touch — silent;
//! - a contact after which he **does not** is the ball being sent — a pass
//!   out;
//! - a player gaining the ball and **still having it** a moment later has
//!   received it — a pass in. One who does not had it roll past him.
//!
//! It is the same trick the animation rig already runs on this recording to
//! give a footballer a backswing — see
//! [`Track::position_ahead`](crate::recording::replay::Track).

use crate::app::input::{FingerPhase, Input, InputEvent};
use crate::players::actors::{Actors, BallState};
use crate::recording::loader::Recording;
use crate::recording::playback::Playback;
use crate::recording::replay::ReplayTracks;
use crate::scene::field::Field;
use crate::scene::net::{GoalCrossing, Netting};
use crate::sound::mixer::{Meeting, Mixer};
use glam::{Vec2, Vec3};
/// The browser's audio engine, once it has been persuaded to hand one over.
///
/// A non-send resource because everything inside it is a JavaScript handle,
/// and lazily filled because a page that has never been touched is not allowed
/// to open one: a viewer who never presses play never creates a context, and
/// so never gets the console warning that comes with creating one nobody
/// asked for.
///
/// `None` after [`Self::amplify`] has run means the browser refused, and the
/// replay is silent for the rest of the session. That is a whole failure
/// mode: it is checked once and never retried, because a browser that says no
/// to Web Audio does not change its mind.
#[derive(Default)]
pub struct Speakers {
    mixer: Option<Mixer>,
    asked: bool,
}

impl Speakers {
    /// The mixer, opening the audio engine on the first call.
    ///
    /// Only ever called on a frame that actually wants a noise — see
    /// [`Soundtrack::follow_playhead`], which returns before this while the
    /// replay is paused or muted.
    fn amplify(&mut self) -> Option<&Mixer> {
        if !self.asked {
            self.asked = true;
            self.mixer = Mixer::open();
        }
        self.mixer.as_ref()
    }

    /// The mixer only if there already is one — never opening it. What the
    /// muted and paused paths use, so that asking for silence does not start
    /// an audio engine to be silent with.
    fn live(&self) -> Option<&Mixer> {
        self.mixer.as_ref()
    }
}

/// A sound the match has earned, worked out and then handed to the mixer.
///
/// Returned rather than played on the spot so the two rules that decide it —
/// which are about football, not about audio — can be checked without a
/// browser to make a noise in.
struct Cue {
    meeting: Meeting,
    /// How hard, 0..1.
    weight: f32,
    /// Where across the picture, -1..1.
    pan: f32,
    /// Seconds of REAL time from now. Non-zero only on the path that reads
    /// the strike before it happens.
    delay: f32,
}

/// Who has the ball, and what has already been played about it.
#[derive(Default)]
pub struct Soundtrack {
    /// Whether the viewer has asked for quiet. Owned here rather than in the
    /// transport bar because the bar is a view of it: the chip reads this and
    /// writes it, and everything else only reads.
    pub muted: bool,
    /// **The last man to have had the ball**, which is not the same as the man
    /// within reach of it now — see [`Soundtrack::possession`] for why it has
    /// to be sticky. `None` only before anybody has touched it.
    holder: Option<u32>,
    /// Whether the ball has already left player reach. The sticky holder
    /// survives a dribble, but a departure is evaluated only on its first
    /// frame, even when it was silent. Later friction or bounces are not his.
    departed: bool,
    /// Whether the ball leaving the current holder has already been heard.
    ///
    /// The pass out is normally played off the animation rig's lookahead, on
    /// time and a tenth of a second before the ball is anywhere; the fallback
    /// below fires on possession actually being lost, which is later. This is
    /// what stops the two from both playing.
    spoken: bool,
    /// Match time of the contact already handed to the mixer, so a strike
    /// that stays visible in the lookahead for several frames is played once.
    struck: Option<f64>,
    /// The same for the arriving end, on its own clock — see
    /// [`Soundtrack::gathered`].
    taken: Option<f64>,
    /// **Whether the ball is in the goal**, latched.
    ///
    /// ⚠ **Not [`Netting::inside_a_goal`] read afresh every frame, which is
    /// what this was.** That volume is the strictest possible reading of "in
    /// the goal" — it has to be, because nothing else separates a ball
    /// bagging the side netting from one flashing past the post — while the
    /// engine settles the ball INTO the mesh, and the mesh bags outward past
    /// the post by up to a third of a metre. So a ball rolling to rest in a
    /// goal grazes the boundary: measured over five recorded matches, two
    /// goals in four left the volume and re-entered it, 7 mm and 40 mm
    /// outside the post, and each re-entry rang the net again. That is the
    /// reported *"two net sounds in a row"* — and the same flicker briefly
    /// re-opens [`Self::possession`] over a dead ball, so the keeper picking
    /// it out of the net is played as a reception.
    ///
    /// A ball goes into a goal once and comes out of it once. So: set on the
    /// edge of the strict volume, cleared on the edge of the slack one. See
    /// [`Netting::clear_of_a_goal`].
    netted: bool,
    crossing: GoalCrossing,
    /// What the ball was doing on the previous frame, so the fallback knows
    /// how hard it was sent.
    carried: Vec3,
    /// …and what it was doing when the present holder came by it, which is
    /// what says whether he ever PLAYED it — see [`Soundtrack::played_it`].
    took: Vec3,
}

impl Soundtrack {
    /// Master level while the replay is running and nobody has asked for
    /// quiet. **This is the volume knob**: every level in the mix is set
    /// relative to a shot, so turning the whole soundtrack up or down is this
    /// number and nothing else.
    const LEVEL: f32 = 1.0;

    /// How long after a contact the recording is asked who has the ball, in
    /// milliseconds of match time.
    ///
    /// Long enough that a pass has unmistakably left its man — even a gentle
    /// five-metre ball is most of the way to its target by now — and short
    /// enough that a dribbler has not yet caught up with and re-touched a
    /// knock, which would make his own dribble look like a pass he received
    /// back.
    const SETTLE_MS: f64 = 750.0;

    /// …and how far the ball may be from him at that moment and still be his,
    /// in metres.
    ///
    /// A man running with the ball knocks it a stride or two ahead and stays
    /// with it; over three quarters of a second even a long knock leaves him
    /// no further behind than this. A ball he has actually passed is six
    /// metres away by then at the gentlest weight anybody passes at.
    const STILL_HIS: f32 = 3.5;

    /// **How high the ball may be and still be AT a man rather than over
    /// him**, in metres.
    ///
    /// ⚠ **Without a ceiling, possession is a shadow on the grass.** The
    /// range in `BallState::nearest` is measured across the ground — the rig
    /// has no use for the other axis, because a shadow is where a man stands
    /// over the ball — so a cross six metres up is owned by every player it
    /// flies OVER. Each one takes the ball off whoever actually played it and
    /// clears `spoken` over somebody who never touched it, the backstop fires
    /// a strike in mid-flight, and the arrival is either heard while the ball
    /// is still in the air above the man or, once he is already the holder
    /// when it lands, never heard at all. A cross, a clearance, a goal kick
    /// and a ball over the top are all that shape, which is how the long
    /// game came to be the silent half of the match.
    ///
    /// The number is the engine's, not one of this module's own: a player is
    /// 1.8 m to the head and reaches 2.2 m with both feet down, a jump takes
    /// that to between 2.5 m and 3.1 m depending on how well he leaps, and
    /// the engine stops letting him CLAIM a ball at 2.8 m — which is this
    /// same question asked where possession is actually decided. Anything
    /// higher is in flight, and a ball in flight belongs to nobody until it
    /// comes down.
    ///
    /// ⚠ **It is now read from the rig rather than copied into this file.**
    /// The `2.8` used to be written out here as well, and the rig's own
    /// impact attribution had no ceiling at all — so the sound was refusing
    /// balls the picture was still drawing a man swinging at. See
    /// [`Actors::OVERHEAD`].
    const OVERHEAD: f32 = Actors::OVERHEAD;

    /// How far apart in match time two contacts have to be to be two
    /// contacts.
    ///
    /// The lookahead re-derives the coming strike every frame off a 30 ms
    /// probe (see [`Actors::next_impact`](crate::players::actors::Actors)), so
    /// the instant it reports wobbles by up to a probe's width while the
    /// playhead closes on it. Anything inside this window is the same strike
    /// seen again.
    const REARM_MS: f64 = 120.0;

    /// The slowest a ball can be moving and count as having been sent — or as
    /// having ARRIVED, which is the same speed asked about at the other end —
    /// in metres per second.
    ///
    /// Only the fallback needs it for the going — the lookahead path knows the
    /// answer outright. Set below the gentlest thing anybody passes at,
    /// because the possession test has already done the work of deciding this
    /// was a pass; all this rules out is a ball trickling out of play off a
    /// shin.
    ///
    /// ⚠ **The arriving end needs it too, and for a reason the weight cannot
    /// cover.** A reception IS the pace coming off the ball, so a ball with no
    /// pace on it did not arrive: it was picked up, walked onto, or carried
    /// back to the centre circle after a goal. The cue's weight goes to zero
    /// there, which does NOT make it silent — every knock has an absolute
    /// floor under it (`Knock`'s soft-pass floor, in `mixer.rs`) so that the
    /// softest real touch still speaks, and a dead ball came through at that
    /// floor.
    const SENT: f32 = 2.5;

    /// **How much the ball's flight has to change at a man for the change to
    /// be HIM** — the heading in radians, and the pace as what is left of it.
    ///
    /// ⚠ **This is what tells a pass out from a ball that merely went past
    /// somebody**, and without it the second was played as the first. The
    /// holder is sticky and the reach is a stride, so a ball travelling
    /// through a crowd makes every man it passes the holder in turn (his
    /// reception is refused, correctly — he does not keep it), and the
    /// backstop then speaks for each of them as it leaves. Measured over a
    /// recorded match: **two thirds of everything the backstop played was a
    /// ball nobody had touched**, on a heading within 5° and a pace within 3%
    /// of what it arrived on. The loudest of them is a shot flying past the
    /// keeper on its way in — the ball is doing 40 m/s, so the phantom is
    /// played at the top of the scale, a tenth of a second before the netting.
    ///
    /// A ball that was played is a ball whose flight is DIFFERENT afterwards:
    /// turned across the ground, quickened, or killed. Nothing else needs to
    /// be true of it — no threshold on how hard, which is the trap the whole
    /// module was built to avoid.
    const TURNED: f32 = 0.21;
    /// A ball that leaves faster than it arrived was struck, whatever it did
    /// with its heading. Friction takes about 3% off a ball rolling past a man
    /// and never adds any.
    const QUICKENED: f32 = 1.15;
    /// …and one that leaves at less than this was stopped by something, which
    /// on a football pitch is a man. Well under what the grass can take off it
    /// over the tenth of a second he is within reach.
    const KILLED: f32 = 0.7;

    /// **The fastest a ball can be travelling when it reaches a man and
    /// still be one he could have played**, in metres per second — the
    /// mirror of [`Self::SENT`], and the gate on [`Self::QUICKENED`] alone.
    ///
    /// ⚠ **Without it, a defender standing beside the shooter is played as
    /// having hit the shot.** Possession here is proximity, and at the moment
    /// a man strikes the ball the nearest body to it is very often not his
    /// own hips but the defender in front of him. That defender becomes the
    /// holder on the frame of the strike — a frame whose measured velocity is
    /// half of the ball before it and half of the ball after — so he takes a
    /// `took` of 19 m/s against a `carried` of 38. A pace of 1.99: the
    /// quickening branch reads it as him having hit the thing, and the
    /// backstop plays HIS strike at the top of the scale a tenth of a second
    /// before the netting. **That is the extra noise reported at a goal**,
    /// and it is the same phantom [`Self::TURNED`] was written to remove,
    /// arriving down the one branch that never asks about the heading.
    ///
    /// Twelve metres a second is a firm driven pass: everything a footballer
    /// takes and knocks on is under it, and everything above it is a ball
    /// already flying. A man who really does hit one that reached him at pace
    /// TURNS it — a first-time shot, a clearance, a block, a save — and
    /// [`Self::TURNED`] is what speaks for all of those, so nothing real is
    /// lost here. Measured over five recorded matches, the phantoms this
    /// removes arrived at 13.5 to 19.2 m/s on a heading within 4°.
    const RECEIVABLE: f32 = 12.0;

    /// How far a contact at the goal line is panned. A broadcast mix is
    /// nearly mono; this is enough to place a kick and not enough to notice
    /// it being placed.
    const SPREAD: f32 = 0.55;

    fn play(
        &mut self,
        recording: &mut Recording,
        ball: &BallState,
        speakers: &mut Speakers,
        activate: bool,
    ) {
        let Recording {
            playback, tracks, ..
        } = recording;
        // A paused replay is a still picture, and nothing is being kicked in
        // a still picture. Muted is the same instruction arriving from the bar
        // instead of from the transport.
        if self.muted || !playback.playing {
            if let Some(mixer) = speakers.live() {
                mixer.listen(0.0);
            }
            self.resync(ball);
            return;
        }

        let Some(mixer) = speakers.amplify() else {
            return;
        };
        // The only thing that gets a viewer who pressed play before the
        // browser trusted the page from silence to sound. Asked on a frame
        // the viewer did something, the only kind of frame a browser resumes
        // audio on; asked on every frame it was a call into JavaScript per
        // frame and a console warning per refusal.
        if activate {
            mixer.wake();
        }
        mixer.listen(Self::LEVEL);

        // A seek — or a cut from the end of one clip to the start of the next
        // — lands the playhead somewhere it has not been playing towards.
        // Everything this resource remembers is about the stretch of match it
        // just left: the strike that was armed for the frame after this one is
        // now forty minutes away, and whoever had the ball no longer does.
        if playback.seeked {
            self.resync(ball);
            return;
        }

        // FIRST, because the latch it keeps is what tells `possession` the
        // ball is out of play — see [`Self::netted`]. It used to run last,
        // and then the two disagreed by a frame at exactly the moment a
        // goal goes in.
        if let Some(pan) = self.netting(ball) {
            mixer.net(pan);
        }
        let sent = self.sent(playback, ball, tracks);
        let changed = self.possession(playback.time_ms, ball, tracks);
        for cue in [sent, changed].into_iter().flatten() {
            mixer.touch(cue.meeting, cue.weight, cue.pan, cue.delay);
        }
        self.carried = ball.velocity;
    }

    /// **The ball being sent**, off the animation rig's own lookahead.
    ///
    /// This is the path that lands on time: the rig reads the coming strike
    /// ahead of the playhead so a footballer can take a backswing, and the
    /// same reading lets the sound be SCHEDULED on the audio clock rather than
    /// fired on the frame it happens to be noticed. `delay` is seconds of
    /// MATCH time and the audio clock runs in real seconds, so it is divided
    /// by the playback speed on the way across.
    ///
    /// A contact the striker still owns three quarters of a second later is a
    /// man running with the ball. It is armed — so the fallback and the
    /// lookahead do not both count it — and then not played.
    fn sent(
        &mut self,
        playback: &Playback,
        ball: &BallState,
        tracks: &mut ReplayTracks,
    ) -> Option<Cue> {
        if !ball.on_pitch || self.netted {
            return None;
        }
        let impact = ball.impact?;
        let contact = impact.contact;
        let when = playback.time_ms + (contact.delay as f64) * 1000.0;
        // The rig chooses a striker from current player positions. Verify
        // that he can still reach the contact when the scheduled sound plays.
        let [x, y, z] = tracks.players.get_mut(&impact.by)?.position_ahead(when)?;
        let player = Field::to_world(x, y, z);
        if Vec2::new(player.x - contact.at.x, player.z - contact.at.z).length()
            > Actors::STRIKE_REACH
        {
            return None;
        }
        if !self.arm(when) {
            return None;
        }
        if Self::keeps_it(tracks, impact.by, when).unwrap_or(false) {
            // His own ball, still. The dribble is the thing this crate is
            // quiet about.
            return None;
        }
        self.spoken = true;
        Some(Cue {
            meeting: Meeting::Struck(contact.kind),
            weight: Self::weight(contact.velocity.length()),
            pan: Self::across(contact.at.x),
            delay: contact.delay / playback.speed.max(0.01),
        })
    }

    /// **The ball arriving**, and the backstop for it leaving.
    ///
    /// Runs off possession changing hands rather than off a contact, which is
    /// what makes it exact about the two moments that matter and blind to
    /// everything between them.
    ///
    /// ⚠ **The holder is sticky, and has to be.** He is the last man to have
    /// had the ball, not the man within reach of it right now — a dribbler
    /// knocks it three metres ahead and is out of reach of his own ball for
    /// most of every stride. Clearing the holder each time that happens turns
    /// one carried ball into a pass out and a pass in per touch, which is the
    /// rattle this whole file exists to remove.
    fn possession(&mut self, now: f64, ball: &BallState, tracks: &mut ReplayTracks) -> Option<Cue> {
        // ⚠ **A ball in the netting is out of play, and a dead ball cannot
        // leave anybody.** The net takes forty metres a second off it inside a
        // tenth of a second — the largest change in the ball's flight anywhere
        // in the match — while the last man it flew past, usually the keeper,
        // is still the holder. Read as a departure that is him hammering it,
        // at the top of the scale, one frame behind the netting: the double
        // that gets reported after a goal. Nothing about a ball in the goal is
        // his, so the holder goes with the play.
        //
        // The LATCH rather than the volume, because the volume flickers as
        // the ball settles into the mesh and every flicker re-opens this for
        // whoever is standing over the dead ball — see [`Self::netted`].
        if self.netted || !ball.on_pitch {
            self.holder = None;
            self.departed = true;
            return None;
        }
        let owner = Self::owner(ball);
        let was_departed = self.departed;
        self.departed = owner.is_none();
        match owner {
            // Nobody within reach: travelling, loose, or knocked ahead of the
            // man running with it.
            None => {
                // Consume even a rejected departure. Without this, the
                // sticky holder can be blamed for a change in ball velocity
                // seconds later, with nobody anywhere near the ball.
                if was_departed {
                    return None;
                }
                let holder = self.holder?;
                // Normally the going has already been heard — [`Self::sent`]
                // fires a tenth of a second earlier off the lookahead — so
                // this speaks only for the passes the rig's own gates are too
                // strict to see. And only if he really has given it up.
                if self.spoken
                    || self.carried.length() <= Self::SENT
                    // …and only if he PLAYED it. A ball that went past him
                    // leaves him exactly as it reached him, and it left him
                    // all the same. See [`Self::played_it`].
                    || !self.played_it()
                    || Self::keeps_it(tracks, holder, now).unwrap_or(false)
                {
                    return None;
                }
                // ⚠ **One departure, one answer — even when the answer is
                // silence.** `spoken` used to be set only where the cue was
                // returned, so a departure the rearm gate refused was
                // re-offered on the NEXT frame, and the next, until the
                // window lapsed — and then played, 120 ms late, as its own
                // contact. That is how a shot the lookahead had already
                // spoken for came back as a second strike off whichever
                // defender the ball had flown past: measured over five
                // recorded matches, a quarter of everything the backstop
                // played, including every full-weight one. The ball left him
                // once; if that instant is inside another contact's window it
                // is that contact, and there is nothing more to say about it.
                self.spoken = true;
                if !self.arm(now) {
                    return None;
                }
                Some(Cue {
                    meeting: Meeting::Struck(Actors::strike_kind(
                        ball.position,
                        self.carried.length(),
                    )),
                    weight: Self::weight(self.carried.length()),
                    pan: Self::across(ball.position.x),
                    delay: 0.0,
                })
            }
            // The man who already had it, back on his own ball between
            // touches. Nothing has changed hands and nothing is played.
            Some(taker) if self.holder == Some(taker) => None,
            // Somebody else has it — but only if he still has it in a moment.
            // A ball rolling past a man's feet puts him nearest for three
            // frames and is not a touch at all.
            Some(taker) => {
                self.holder = Some(taker);
                self.took = self.carried;
                self.spoken = false;
                // A ball with no pace on it did not arrive at him: he has
                // walked onto a dead one, picked it out of the net, or is
                // carrying it back to the middle. See [`Self::SENT`].
                if self.carried.length() <= Self::SENT {
                    return None;
                }
                // …and the clock is only spent on an arrival that is really
                // one, so a ball rolling past one man cannot deafen the man
                // it reaches a moment later.
                if !Self::keeps_it(tracks, taker, now).unwrap_or(false) || !self.gathered(now) {
                    return None;
                }
                Some(Cue {
                    meeting: Meeting::Received,
                    weight: Self::weight(self.carried.length()),
                    pan: Self::across(ball.position.x),
                    delay: 0.0,
                })
            }
        }
    }

    /// **Did the holder actually play the ball, or did it go past him?**
    ///
    /// Asked of the two velocities the resource already carries: what the ball
    /// was doing when he came by it, and what it is doing as it leaves him. A
    /// man who played it changed one of them — he turned it, he hit it harder,
    /// or he stopped it. A ball that merely passed through his stride arrives
    /// and departs on the same line at the same pace, and the only reason it
    /// was ever "his" is that possession here is a proximity and a footballer
    /// is a stride wide. See [`Self::TURNED`].
    ///
    /// Across the ground, because the other axis is gravity: a ball in flight
    /// gains a metre a second of fall every tenth of a second whoever is
    /// standing under it, and a bounce reverses the whole of it.
    fn played_it(&self) -> bool {
        let took = Vec2::new(self.took.x, self.took.z);
        let left = Vec2::new(self.carried.x, self.carried.z);
        let (before, after) = (took.length(), left.length());
        // He came by a ball that was not going anywhere and it is going
        // somewhere now: nobody else moved it.
        if before <= Self::SENT {
            return true;
        }
        let pace = after / before;
        // A ball he turned, or one he stopped, is his whatever pace it
        // arrived at. A ball that merely LEFT FASTER is only his if it
        // reached him slowly enough to be played — see [`Self::RECEIVABLE`].
        took.angle_to(left).abs() > Self::TURNED
            || pace <= Self::KILLED
            || (pace >= Self::QUICKENED && before <= Self::RECEIVABLE)
    }

    /// **Does `id` still have the ball a moment after `when`?**
    ///
    /// The one question this module turns on, and the recording can simply be
    /// asked it — see the note at the top of the file. `None` when either
    /// track has nothing to say that far ahead, which is the honest answer at
    /// the very end of a clip; both callers read that as "he does not", so a
    /// contact at the edge of a recording is played rather than swallowed.
    fn keeps_it(tracks: &mut ReplayTracks, id: u32, when: f64) -> Option<bool> {
        let settled = when + Self::SETTLE_MS;
        let ball = tracks.ball.position_ahead(settled)?;
        let man = tracks.players.get_mut(&id)?.position_ahead(settled)?;
        let ball = Field::to_world(ball[0], ball[1], ball[2]);
        // ⚠ **Nobody keeps a ball that has gone IN.** The one man reliably
        // standing next to a ball in the netting is the keeper it has just
        // beaten, so without this the question answers yes for him and the
        // shot is played as HIM RECEIVING IT, a frame or two ahead of the
        // netting. That is the double heard when a goal goes in.
        //
        // The SLACK volume, because this one reads a future position off the
        // track and there is no latch out there to steady it — and the cost
        // of the strict volume flickering here is the wrong way round: it
        // would say the beaten keeper keeps the ball, and swallow the shot.
        if !Netting::clear_of_a_goal(ball) {
            return Some(false);
        }
        let man = Field::to_world(man[0], man[1], man[2]);
        // Across the ground only: a ball over his head is still his.
        Some(Vec2::new(ball.x - man.x, ball.z - man.z).length() <= Self::STILL_HIS)
    }

    /// Who is carrying the ball, if anybody.
    ///
    /// [`Actors::STRIKE_REACH`] rather than a radius of this module's own:
    /// "close enough to have played it" is one question with one answer, and
    /// the rig already owns it. It owns one AXIS of it, though — the reach is
    /// a distance across the grass — so the height the rig has no use for is
    /// added here, and it is the difference between a man on the ball and a
    /// man a ball is flying over. See [`Self::OVERHEAD`].
    fn owner(ball: &BallState) -> Option<u32> {
        if !ball.on_pitch {
            return None;
        }
        // In the gloves he is holding it whatever the distance says — the
        // drawn ball is displaced to his hands and the recorded one is not.
        if let Some(keeper) = ball.held_by {
            return Some(keeper);
        }
        if ball.position.y > Self::OVERHEAD {
            return None;
        }
        ball.nearest
            .filter(|(_, range)| *range <= Actors::STRIKE_REACH)
            .map(|(id, _)| id)
    }

    /// The ball crossing into the netting, on the frame it does — and the
    /// latch that says it is still in there. See [`Self::netted`].
    ///
    /// Returns where across the picture to ring the net, on that one frame
    /// and no other. Returned rather than played on the spot for the reason
    /// [`Cue`] gives: what decides it is football, and football can be
    /// checked without a browser to make a noise in.
    fn netting(&mut self, ball: &BallState) -> Option<f32> {
        if !ball.on_pitch {
            self.netted = false;
            self.crossing = GoalCrossing::default();
            return None;
        }
        let missed = self.crossing.missed(ball.position);
        if !self.netted {
            if !missed && Netting::inside_a_goal(ball.position) {
                self.netted = true;
                return Some(Self::across(ball.position.x));
            }
            return None;
        }
        if Netting::clear_of_a_goal(ball.position) {
            self.netted = false;
        }
        None
    }

    /// Whether a contact at this match time is a new one, and remembers it if
    /// so. The single gate both paths go through.
    fn arm(&mut self, when: f64) -> bool {
        if self
            .struck
            .is_some_and(|last| when <= last + Self::REARM_MS)
        {
            return false;
        }
        self.struck = Some(when);
        true
    }

    /// Whether an arrival at this match time is a new one — the same gate as
    /// [`Self::arm`], on its own clock.
    ///
    /// ⚠ **It cannot share the strike's.** The lookahead arms a contact up to
    /// 150 ms AHEAD of the playhead, and an arrival inside that window is a
    /// different event rather than the same one seen twice: sharing the clock
    /// swallowed 359 real arrivals over a recorded match to collapse 178.
    ///
    /// What it does collapse is **two men standing over the same ball**. The
    /// nearer of them owns it, and in a crowd that flickers from frame to
    /// frame — one, the other, back again — and every flip that keeps the ball
    /// is another arrival. Measured in the goalmouth scramble before a goal:
    /// four in eighty milliseconds, which is not a pass being received, it is
    /// a rattle.
    fn gathered(&mut self, now: f64) -> bool {
        if self.taken.is_some_and(|last| now <= last + Self::REARM_MS) {
            return false;
        }
        self.taken = Some(now);
        true
    }

    /// How hard it was hit, 0..1, off the speed involved.
    ///
    /// Against [`Actors::HAMMERED`] — the crate's existing p90 of a recorded
    /// match's strikes — rather than a number of this module's own. A second
    /// figure for "hit as hard as anybody hits one" is how the picture and the
    /// sound come to disagree about which of them was a shot.
    fn weight(speed: f32) -> f32 {
        (speed / Actors::HAMMERED).clamp(0.0, 1.0)
    }

    /// Where a point on the pitch sits across the picture, -1..1.
    ///
    /// The pitch's LENGTH is what runs left to right on screen: the main
    /// camera sits on a touchline looking across, so the two goals are the two
    /// sides of the frame. See [`Mixer::aim`](crate::sound::mixer::Mixer).
    fn across(x: f32) -> f32 {
        (x / Field::HALF_LENGTH).clamp(-1.0, 1.0) * Self::SPREAD
    }

    /// Forgets everything about the stretch of match just left, and adopts
    /// wherever the playhead now is as the state of the world without making
    /// a noise about any of it.
    fn resync(&mut self, ball: &BallState) {
        self.struck = None;
        self.taken = None;
        self.spoken = false;
        self.holder = Self::owner(ball);
        self.departed = self.holder.is_none();
        // The SLACK volume on a seek: a ball already lying in the netting has
        // had its rustle, whether or not this playhead is the one that heard
        // it, and re-arming on a ball a centimetre outside the strict volume
        // is how a scrub across a goal rings the net a second time.
        self.crossing = GoalCrossing::default();
        self.netted = ball.on_pitch && !Netting::clear_of_a_goal(ball.position);
        self.carried = ball.velocity;
        self.took = ball.velocity;
    }
}

/// The mixer and its contact history have the same lifetime as the recording.
#[derive(Default)]
pub struct MatchAudio {
    soundtrack: Soundtrack,
    speakers: Speakers,
}
impl MatchAudio {
    pub fn frame(
        &mut self,
        recording: &mut Recording,
        ball: &BallState,
        input: &Input,
        muted: bool,
    ) {
        let activate = input.events.iter().any(|e| {
            matches!(
                e,
                InputEvent::Button { pressed: true, .. }
                    | InputEvent::Key { pressed: true, .. }
                    | InputEvent::Touch {
                        phase: FingerPhase::Started,
                        ..
                    }
            )
        });
        self.soundtrack.muted = muted;
        self.soundtrack
            .play(recording, ball, &mut self.speakers, activate);
    }
}

/// The rules here that are about a football match rather than about audio:
/// who has the ball, and which of the things done to it are worth hearing.
#[cfg(test)]
mod possession {
    use super::*;
    use crate::players::actors::{Contact, Impact, Strike};
    use crate::recording::replay::Sample;

    /// A ball on the deck, `range` metres from player 7.
    fn ball(range: f32) -> BallState {
        BallState {
            position: Vec3::new(0.0, 0.2, 0.0),
            on_pitch: true,
            nearest: Some((7, range)),
            ..Default::default()
        }
    }

    /// Engine units for a distance in metres along the pitch.
    fn units(metres: f32) -> f32 {
        metres / Field::METERS_PER_UNIT
    }

    /// A straight run from one point to another over a second, sampled at the
    /// recorder's own 30 ms step.
    ///
    /// ⚠ **The step matters.** A track reads a wide gap the way the recorder
    /// writes one ([`Track`](crate::recording::replay::Track)): the thing stood
    /// still until the last period. A fixture written with two samples a
    /// second apart therefore describes nobody moving and then a cut, which is
    /// how this file's first pass "proved" that a twelve-metre pass never left
    /// its man.
    ///
    /// Metres in, engine units out: `x` and `y` are the 0.125 m grid.
    fn run(from: (f32, f32), to: (f32, f32), height: f32) -> Vec<Sample> {
        const STEP_MS: u32 = 30;
        const OVER_MS: u32 = 1_000;
        (0..=OVER_MS / STEP_MS)
            .map(|step| {
                let t = step * STEP_MS;
                let f = (t as f32 / OVER_MS as f32).min(1.0);
                Sample {
                    t,
                    x: units(from.0 + (to.0 - from.0) * f),
                    y: units(from.1 + (to.1 - from.1) * f),
                    // Height is already metric — the one axis that is not the
                    // grid. See `Field::to_world`.
                    z: height * f,
                }
            })
            .collect()
    }

    /// A recording of one ball and player 7, each running a straight line.
    fn recording(ball: Vec<Sample>, man: Vec<Sample>) -> ReplayTracks {
        let mut tracks = ReplayTracks::default();
        tracks.ball.merge(ball);
        tracks.players.entry(7).or_default().merge(man);
        tracks
    }

    /// **The whole point.** A man carrying the ball knocks it ahead and runs
    /// after it, so three quarters of a second later it is still at his feet —
    /// and that touch must not be played.
    #[test]
    fn a_dribbler_still_has_the_ball_and_so_makes_no_sound() {
        // Ball knocked from 100 to 104 m along the pitch; he follows it from
        // 99 to 103.2. Under a metre apart when the question is asked.
        let mut tracks = recording(
            run((100.0, 30.0), (104.0, 30.0), 0.0),
            run((99.0, 30.0), (103.2, 30.0), 0.0),
        );
        assert_eq!(
            Soundtrack::keeps_it(&mut tracks, 7, 0.0),
            Some(true),
            "his own knock was heard as a pass"
        );
    }

    /// …and the same knock, once he has actually passed it, is not his any
    /// more. Even a gentle five-metre ball is well clear of him by then.
    #[test]
    fn a_pass_has_left_its_man() {
        let mut tracks = recording(
            run((100.0, 30.0), (112.0, 30.0), 0.0),
            // He plays it and stops.
            run((99.5, 30.0), (100.5, 30.0), 0.0),
        );
        assert_eq!(Soundtrack::keeps_it(&mut tracks, 7, 0.0), Some(false));
    }

    /// …and the shortest thing anybody would call a pass is still a pass. A
    /// five-metre ball is clear of the man who played it well before the
    /// question is asked, which is what lets the whole test work without a
    /// threshold on how hard the ball was hit.
    #[test]
    fn even_a_five_metre_ball_has_left_him() {
        let mut tracks = recording(
            run((100.0, 30.0), (105.0, 30.0), 0.0),
            run((99.6, 30.0), (99.9, 30.0), 0.0),
        );
        assert_eq!(Soundtrack::keeps_it(&mut tracks, 7, 0.0), Some(false));
    }

    /// A ball over a man's head is still a ball he is under. The test is
    /// across the ground, not through the air.
    #[test]
    fn height_does_not_take_the_ball_off_him() {
        let mut tracks = recording(
            // Straight up off his own boot and hanging over him.
            run((100.0, 30.0), (100.5, 30.0), 6.0),
            run((100.0, 30.0), (100.2, 30.0), 0.0),
        );
        assert_eq!(Soundtrack::keeps_it(&mut tracks, 7, 0.0), Some(true));
    }

    /// Nothing streamed yet is not "he lost it" — but both callers read it as
    /// a sound worth playing, because a contact at the very edge of a clip is
    /// better heard than swallowed.
    #[test]
    fn a_track_that_says_nothing_is_not_a_dribble() {
        let mut nothing = ReplayTracks::default();
        assert_eq!(Soundtrack::keeps_it(&mut nothing, 7, 0.0), None);
        assert!(!Soundtrack::keeps_it(&mut nothing, 7, 0.0).unwrap_or(false));
    }

    /// Possession is the rig's own reach, and a ball out of play belongs to
    /// nobody however close somebody is standing.
    #[test]
    fn who_has_the_ball() {
        assert_eq!(Soundtrack::owner(&ball(0.5)), Some(7));
        assert_eq!(Soundtrack::owner(&ball(Actors::STRIKE_REACH + 0.1)), None);

        let mut gone = ball(0.5);
        gone.on_pitch = false;
        assert_eq!(Soundtrack::owner(&gone), None);

        // A keeper holding it owns it whatever the recorded distance says:
        // the drawn ball is displaced into his gloves and the recorded one is
        // not, so the range can read as anything.
        let mut gathered = ball(9.0);
        gathered.held_by = Some(1);
        assert_eq!(Soundtrack::owner(&gathered), Some(1));
    }

    /// ⚠ **A ball in flight belongs to nobody it passes over.** The reach is
    /// a distance across the grass, so a cross six metres up reads as being
    /// at the feet of every man under it. See [`Soundtrack::OVERHEAD`].
    #[test]
    fn a_ball_in_flight_belongs_to_nobody_it_passes_over() {
        let mut over = ball(0.4);
        over.position.y = 6.0;
        assert_eq!(Soundtrack::owner(&over), None, "it is over him, not at him");

        // Dropping onto him it is his again, a shade before it lands — which
        // is when a man plays a dropping ball.
        over.position.y = Soundtrack::OVERHEAD - 0.4;
        assert_eq!(Soundtrack::owner(&over), Some(7));

        // And a ball met with the head is a ball he reached.
        over.position.y = 1.9;
        assert_eq!(Soundtrack::owner(&over), Some(7), "he can head that");
    }

    /// **The long game was the silent half of the match.** A cross flies over
    /// a man on its way to the far post: taken across the grass alone he owns
    /// it while it is six metres above him, which costs the man who crossed
    /// it the ball and plays the arrival into thin air — and then leaves the
    /// real arrival silent, because by the time it lands he is already the
    /// holder and nothing has changed hands.
    #[test]
    fn a_cross_is_heard_arriving_and_not_before() {
        let mut taken = recording(
            run((112.0, 30.0), (113.0, 30.0), 0.0),
            run((112.4, 30.0), (113.2, 30.0), 0.0),
        );
        let mut soundtrack = Soundtrack {
            holder: Some(3),
            // The ball leaving him has already been heard off the lookahead.
            spoken: true,
            carried: Vec3::new(18.0, 0.0, 0.0),
            ..Default::default()
        };

        let mut over = ball(0.4);
        over.position.y = 6.0;
        assert!(
            soundtrack.possession(0.0, &over, &mut taken).is_none(),
            "the ball was heard arriving while it was still in the air"
        );
        assert_eq!(
            soundtrack.holder,
            Some(3),
            "a man it flew over took it off the man who crossed it"
        );

        // …and now it comes down on him.
        let arrival = soundtrack
            .possession(0.0, &ball(0.4), &mut taken)
            .expect("the cross arriving is a sound");
        assert!(matches!(arrival.meeting, Meeting::Received));
        assert_eq!(soundtrack.holder, Some(7));
    }

    /// **An aerial contact is heard on its way out.** The lookahead never
    /// sees a header — the ball does not multiply its speed, it turns round —
    /// so the backstop is the whole of it: he is under the dropping ball, he
    /// does not keep it, and the moment it climbs off his head it has left
    /// him. Before the ceiling above, it never left him at all: it was still
    /// within a stride of him across the grass while it was three metres up.
    #[test]
    fn a_header_is_heard_when_it_leaves_him() {
        // Headed twenty metres back the way it came, climbing as it goes.
        let mut cleared = recording(
            run((100.0, 30.0), (80.0, 30.0), 4.0),
            run((100.0, 30.0), (100.5, 30.0), 0.0),
        );
        let mut soundtrack = Soundtrack {
            holder: Some(7),
            carried: Vec3::new(-14.0, 6.0, 0.0),
            ..Default::default()
        };

        let climbing = BallState {
            position: Vec3::new(0.0, 3.0, 0.0),
            on_pitch: true,
            nearest: Some((7, 0.8)),
            ..Default::default()
        };
        let out = soundtrack
            .possession(0.0, &climbing, &mut cleared)
            .expect("the header leaving him is a sound");
        assert!(
            matches!(out.meeting, Meeting::Struck(Strike::Head)),
            "a ball off the top of his head was played as a boot"
        );
        assert!(soundtrack.spoken, "and it is not said twice");
    }

    /// ⚠ **The bug this design nearly shipped with.** A dribbler knocks the
    /// ball three metres ahead, so for most of every stride it is out of his
    /// reach and possession reads as nobody's. Taken at face value that is a
    /// pass out and then a pass in, per touch, for the whole run — the exact
    /// rattle the file exists to remove. The holder has to be sticky.
    #[test]
    fn a_knock_ahead_of_himself_is_not_a_pass_and_back() {
        // He is running with it and stays with it, as `keeps_it` sees.
        let mut tracks = recording(
            run((100.0, 30.0), (104.0, 30.0), 0.0),
            run((99.0, 30.0), (103.2, 30.0), 0.0),
        );
        let mut soundtrack = Soundtrack {
            holder: Some(7),
            carried: Vec3::new(5.0, 0.0, 0.0),
            ..Default::default()
        };

        // Mid-knock: the ball is three metres in front of him, so nobody is
        // within reach of it.
        let loose = BallState {
            position: Vec3::new(0.0, 0.1, 0.0),
            on_pitch: true,
            nearest: Some((7, 3.0)),
            ..Default::default()
        };
        assert!(
            soundtrack.possession(0.0, &loose, &mut tracks).is_none(),
            "his own knock was played as a pass out"
        );
        assert_eq!(soundtrack.holder, Some(7), "it is still his ball");

        // …and catching up with it is not receiving a pass.
        assert!(
            soundtrack
                .possession(0.0, &ball(0.5), &mut tracks)
                .is_none(),
            "catching his own knock was played as a reception"
        );
    }

    /// …while the ball actually leaving him, to a man who keeps it, is the
    /// pair of sounds a move is supposed to make.
    #[test]
    fn a_pass_is_heard_going_and_arriving() {
        let mut gone = recording(
            run((100.0, 30.0), (112.0, 30.0), 0.0),
            run((99.5, 30.0), (100.5, 30.0), 0.0),
        );
        let mut soundtrack = Soundtrack {
            holder: Some(7),
            carried: Vec3::new(12.0, 0.0, 0.0),
            ..Default::default()
        };

        let away = BallState {
            position: Vec3::new(0.0, 0.1, 0.0),
            on_pitch: true,
            nearest: Some((7, 4.0)),
            ..Default::default()
        };
        let out = soundtrack
            .possession(0.0, &away, &mut gone)
            .expect("the ball leaving him is a sound");
        assert!(matches!(out.meeting, Meeting::Struck(_)));
        assert!(soundtrack.spoken, "and it is not said twice");

        // Now a different man gets it and keeps it.
        let mut taken = recording(
            run((112.0, 30.0), (113.0, 30.0), 0.0),
            run((112.4, 30.0), (113.2, 30.0), 0.0),
        );
        let mut receiving = Soundtrack {
            holder: Some(3),
            carried: Vec3::new(9.0, 0.0, 0.0),
            ..Default::default()
        };
        let arrival = receiving
            .possession(0.0, &ball(0.4), &mut taken)
            .expect("the ball arriving is a sound");
        assert!(matches!(arrival.meeting, Meeting::Received));
        assert_eq!(receiving.holder, Some(7));
    }

    /// A ball that merely rolls past a man's boots put him nearest for three
    /// frames. He never had it, so nothing arrived.
    #[test]
    fn a_ball_rolling_past_a_man_is_not_a_reception() {
        let mut through = recording(
            run((100.0, 30.0), (112.0, 30.0), 0.0),
            run((100.2, 30.0), (100.6, 30.0), 0.0),
        );
        let mut soundtrack = Soundtrack {
            holder: Some(3),
            carried: Vec3::new(12.0, 0.0, 0.0),
            ..Default::default()
        };
        assert!(
            soundtrack
                .possession(0.0, &ball(0.6), &mut through)
                .is_none()
        );
    }

    /// ⚠ **The double heard when the ball hits the net.** A shot passes the
    /// keeper on its way in, which puts him within a stride of it for a few
    /// frames and makes him the holder; a frame later it is past him and "the
    /// ball has left him" — played as a strike at 40 m/s, the top of the
    /// scale, a tenth of a second before the netting. Two thirds of everything
    /// the backstop ever played was this, and the ball's own flight says it
    /// never happened: it went past him on the same heading at the same pace.
    #[test]
    fn a_ball_flying_past_a_man_is_not_him_kicking_it() {
        // It never becomes his: twelve metres on in three quarters of a second.
        let mut past = recording(
            run((100.0, 30.0), (112.0, 30.0), 0.0),
            run((100.2, 30.0), (100.6, 30.0), 0.0),
        );
        let mut soundtrack = Soundtrack {
            holder: Some(7),
            took: Vec3::new(39.6, 0.0, 0.0),
            // Two per cent slower, which is the grass and not a boot.
            carried: Vec3::new(38.8, 0.0, 0.0),
            ..Default::default()
        };
        let away = BallState {
            position: Vec3::new(0.0, 0.1, 0.0),
            on_pitch: true,
            nearest: Some((7, 4.0)),
            ..Default::default()
        };
        assert!(
            soundtrack.possession(0.0, &away, &mut past).is_none(),
            "a shot flying past him was played as him striking it"
        );

        // He must reach it again before a later turn can be his contact.
        assert!(soundtrack.possession(30.0, &ball(0.5), &mut past).is_none());
        soundtrack.carried = Vec3::new(0.0, 0.0, 30.0);
        assert!(
            soundtrack.possession(60.0, &away, &mut past).is_some(),
            "a ball turned square off him is a contact"
        );
    }

    #[test]
    fn a_loose_ball_cannot_reconsider_a_silent_departure() {
        for later in [
            Vec3::new(6.0, 0.0, 0.0),  // Friction after it passed him.
            Vec3::new(0.0, 0.0, 10.0), // A turn far from any player.
            Vec3::new(14.0, 0.0, 0.0), // A later speed change.
        ] {
            let mut tracks = recording(
                run((50.0, 30.0), (62.0, 30.0), 0.0),
                run((50.0, 30.0), (50.0, 30.0), 0.0),
            );
            let mut soundtrack = Soundtrack {
                holder: Some(7),
                took: Vec3::new(10.0, 0.0, 0.0),
                carried: Vec3::new(9.8, 0.0, 0.0),
                ..Default::default()
            };
            assert!(
                soundtrack
                    .possession(0.0, &ball(2.0), &mut tracks)
                    .is_none()
            );
            soundtrack.carried = later;
            let loose = BallState {
                on_pitch: true,
                nearest: None,
                ..Default::default()
            };
            assert!(
                soundtrack.possession(200.0, &loose, &mut tracks).is_none(),
                "a velocity change {later:?} far from a player became a kick"
            );
        }
    }

    #[test]
    fn a_silent_dribble_cannot_become_a_pass_when_lookahead_runs_out() {
        let mut tracks = recording(
            run((50.0, 30.0), (54.0, 30.0), 0.0),
            run((49.0, 30.0), (53.2, 30.0), 0.0),
        );
        let mut soundtrack = Soundtrack {
            holder: Some(7),
            carried: Vec3::new(5.0, 0.0, 0.0),
            ..Default::default()
        };
        assert!(
            soundtrack
                .possession(0.0, &ball(3.0), &mut tracks)
                .is_none()
        );
        assert!(Soundtrack::keeps_it(&mut tracks, 7, 1500.0).is_none());
        assert!(
            soundtrack
                .possession(1500.0, &ball(3.0), &mut tracks)
                .is_none()
        );
    }

    #[test]
    fn a_missing_ball_is_not_a_departure() {
        let mut soundtrack = Soundtrack {
            holder: Some(7),
            carried: Vec3::new(12.0, 0.0, 0.0),
            ..Default::default()
        };
        assert!(
            soundtrack
                .possession(0.0, &BallState::default(), &mut ReplayTracks::default())
                .is_none()
        );
        assert_eq!(soundtrack.holder, None);
    }

    #[test]
    fn a_scheduled_strike_needs_a_player_at_the_contact_time() {
        let at = Field::to_world(units(50.0), units(30.0), 0.2);
        let contact = Contact {
            at,
            velocity: Vec3::new(12.0, 0.0, 0.0),
            delay: 0.15,
            kind: Strike::Boot,
        };
        let ball = BallState {
            on_pitch: true,
            impact: Some(Impact { by: 7, contact }),
            ..Default::default()
        };
        for (start, end, audible) in [
            (50.0, 50.0, true),
            (51.5, 57.5, false), // Near now, out of reach when it is struck.
            (52.5, 46.5, true),  // Runs into reach before contact.
        ] {
            let mut tracks = recording(
                run((50.0, 30.0), (62.0, 30.0), 0.0),
                run((start, 30.0), (end, 30.0), 0.0),
            );
            let mut soundtrack = Soundtrack::default();
            assert_eq!(
                soundtrack
                    .sent(&Playback::new(1000.0), &ball, &mut tracks)
                    .is_some(),
                audible
            );
            assert_eq!(soundtrack.struck.is_some(), audible);
        }
        assert!(
            Soundtrack::default()
                .sent(&Playback::new(1000.0), &ball, &mut ReplayTracks::default())
                .is_none()
        );
    }

    /// ⚠ **The other way the same phantom gets in, and the one still heard at
    /// a goal.** At the instant a shot is struck the nearest body to the ball
    /// is very often the defender in front of the striker rather than the
    /// striker's own hips, so the defender becomes the holder — on a frame
    /// whose measured velocity is half of the ball before the strike and half
    /// of it after. He is handed a `took` of 19 m/s against a `carried` of 38,
    /// the quickening branch reads that as him having hit it, and the backstop
    /// plays his strike at the top of the scale a tenth of a second before the
    /// netting. See [`Soundtrack::RECEIVABLE`].
    #[test]
    fn a_ball_already_flying_did_not_quicken_at_him() {
        let mut past = recording(
            run((100.0, 30.0), (112.0, 30.0), 0.0),
            run((100.2, 30.0), (100.6, 30.0), 0.0),
        );
        let away = BallState {
            position: Vec3::new(0.0, 0.1, 0.0),
            on_pitch: true,
            nearest: Some((7, 4.0)),
            ..Default::default()
        };
        let mut soundtrack = Soundtrack {
            holder: Some(7),
            // Straddling the strike: the shot is already away.
            took: Vec3::new(19.2, 0.0, 0.0),
            carried: Vec3::new(38.3, 0.0, 0.0),
            ..Default::default()
        };
        assert!(
            soundtrack.possession(0.0, &away, &mut past).is_none(),
            "a shot accelerating past him was played as his"
        );

        // A ball he actually ran onto — a gentle roll away, smashed — is his,
        // and it is the whole reason the quickening branch exists.
        let mut ran_onto = Soundtrack {
            holder: Some(7),
            took: Vec3::new(4.0, 0.0, 0.0),
            carried: Vec3::new(30.0, 0.0, 0.0),
            ..Default::default()
        };
        assert!(
            ran_onto.possession(0.0, &away, &mut past).is_some(),
            "a ball he ran onto and hit is a contact"
        );
    }

    /// ⚠ **One departure, one answer — even when the answer is silence.** The
    /// backstop used to mark a departure as spoken for only where it actually
    /// played, so one refused by the rearm gate came back on the next frame,
    /// and the next, until the window lapsed — and was then played as its own
    /// contact 120 ms late. That is how a shot the lookahead had already
    /// spoken for returned as a second strike off the man it flew past.
    #[test]
    fn a_departure_inside_another_contacts_window_is_never_replayed() {
        let mut past = recording(
            run((100.0, 30.0), (112.0, 30.0), 0.0),
            run((100.2, 30.0), (100.6, 30.0), 0.0),
        );
        let away = BallState {
            position: Vec3::new(0.0, 0.1, 0.0),
            on_pitch: true,
            nearest: Some((7, 4.0)),
            ..Default::default()
        };
        let mut soundtrack = Soundtrack {
            holder: Some(7),
            // The lookahead armed the strike on the frame it happened.
            struck: Some(0.0),
            took: Vec3::new(4.0, 0.0, 0.0),
            carried: Vec3::new(30.0, 0.0, 0.0),
            ..Default::default()
        };
        // Every frame from the departure until well past the rearm window.
        for now in [10.0, 40.0, 80.0, 121.0, 200.0, 400.0] {
            assert!(
                soundtrack.possession(now, &away, &mut past).is_none(),
                "the same departure came back at {now} ms"
            );
        }
    }

    /// **A ball in the netting is out of play.** The net takes forty metres a
    /// second off it in a tenth of a second — the biggest change in its flight
    /// all match — and the man it flew past on the way in is still the holder,
    /// so that reads as him hammering it. The only thing a ball in the goal
    /// can still make is the netting.
    #[test]
    fn a_ball_in_the_net_leaves_nobody() {
        let mut tracks = recording(
            run((100.0, 30.0), (112.0, 30.0), 0.0),
            run((100.2, 30.0), (100.6, 30.0), 0.0),
        );
        let mut soundtrack = Soundtrack {
            holder: Some(7),
            took: Vec3::new(39.0, 0.0, 0.0),
            // What the netting left of it.
            carried: Vec3::new(17.9, 0.0, 0.0),
            ..Default::default()
        };
        let scored = BallState {
            position: Vec3::new(Field::HALF_LENGTH + 0.5, 0.4, 0.0),
            on_pitch: true,
            nearest: Some((7, 3.0)),
            ..Default::default()
        };
        // In the order `follow_playhead` runs them: the netting pass sets the
        // latch this reads. See [`Soundtrack::netted`].
        assert!(soundtrack.netting(&scored).is_some(), "it went in");
        assert!(
            soundtrack.possession(0.0, &scored, &mut tracks).is_none(),
            "the netting stopping the ball was played as a kick"
        );
        assert_eq!(soundtrack.holder, None, "a dead ball is nobody's");
    }

    #[test]
    fn a_miss_dropping_behind_the_bar_is_silent() {
        let ball = |depth: f32, height| BallState {
            position: Vec3::new(Field::HALF_LENGTH + depth, height, 0.),
            on_pitch: true,
            ..Default::default()
        };
        let mut sound = Soundtrack::default();
        for sample in [ball(-0.2, 2.8), ball(0.4, 2.66), ball(1.6, 2.33)] {
            assert!(sound.netting(&sample).is_none());
        }
        assert!(!sound.netted);
        assert!(sound.netting(&ball(-0.3, 1.)).is_none());
        assert!(sound.netting(&ball(0.4, 1.)).is_some());
    }

    /// ⚠ **A ball goes into a goal ONCE.** `Netting::inside_a_goal` is the
    /// strictest possible reading of the volume — it stops at the post,
    /// because nothing else separates a ball bagging the side netting from
    /// one flashing past — while the engine settles the ball INTO the mesh,
    /// which bags outward past the post. So a goal rolling to rest grazes the
    /// boundary, and edge-triggering on it rang the net two and three times:
    /// measured over five recorded matches, two goals in four, 7 mm and
    /// 40 mm outside the post. The reported *"two net sounds in a row"*.
    #[test]
    fn a_goal_rings_the_net_once_however_the_ball_settles() {
        let inside = |across: f32| BallState {
            position: Vec3::new(Field::HALF_LENGTH + 0.9, 0.4, across),
            on_pitch: true,
            ..Default::default()
        };
        let mut soundtrack = Soundtrack::default();
        assert!(soundtrack.netting(&inside(0.0)).is_some(), "it went in");
        // Rolling into the side netting: a few centimetres outside the strict
        // volume, still lying in the mesh.
        let post = Field::PHYSICS_GOAL_HALF_WIDTH + Field::POST_RADIUS;
        for graze in [post + 0.01, post + 0.04, post + 0.3, post - 0.05] {
            assert!(
                soundtrack.netting(&inside(graze)).is_none(),
                "the net rang again for a ball {:.2} m outside the post",
                graze - post
            );
        }
        // …and once it really is out — the restart, on the centre spot — the
        // next one can ring.
        let away = BallState {
            position: Vec3::ZERO,
            on_pitch: true,
            ..Default::default()
        };
        assert!(soundtrack.netting(&away).is_none(), "nothing to hear yet");
        assert!(!soundtrack.netted, "the ball is out of the goal");
        assert!(soundtrack.netting(&inside(0.0)).is_some(), "the next goal");
    }

    /// ⚠ **Nobody keeps a ball that has gone in.** The one man reliably next
    /// to a ball in the netting is the keeper it has just beaten, so the shot
    /// that beat him answered "is it with him in three quarters of a second?"
    /// with yes — and was played as him RECEIVING it, a frame ahead of the
    /// netting. The other half of the double heard at a goal.
    #[test]
    fn nobody_keeps_a_ball_that_has_gone_in() {
        let goal_line = Field::HALF_LENGTH;
        // Down the middle of the goal: the fixture's second coordinate is
        // measured from a touchline, so the goal is at HALF_WIDTH and not at
        // the 30 m the rest of these tests use for open play.
        let middle = Field::HALF_WIDTH;
        let mut scored = recording(
            // Along the pitch and over the line, ending in the netting.
            run((100.0, middle), (108.0, middle), 0.0),
            // The keeper, standing on his line the whole way.
            run((105.0, middle), (105.4, middle), 0.0),
        );
        let settled = Soundtrack::keeps_it(&mut scored, 7, 0.0);
        let ball = scored
            .ball
            .position_ahead(Soundtrack::SETTLE_MS)
            .expect("the fixture reaches the settle");
        let ball = Field::to_world(ball[0], ball[1], ball[2]);
        assert!(
            ball.x > goal_line,
            "the fixture has to put the ball over the line: {ball:?}"
        );
        assert_eq!(settled, Some(false), "the keeper was given the goal");
    }

    /// Two men over the same ball: the nearer owns it, and in a crowd that
    /// flickers frame to frame. Every flip is another arrival, and four of
    /// them inside a tenth of a second is a rattle rather than a pass.
    #[test]
    fn two_men_over_the_same_ball_are_one_arrival() {
        let mut soundtrack = Soundtrack::default();
        assert!(soundtrack.gathered(2_653_620.0));
        for flicker in [2_653_630.0, 2_653_680.0, 2_653_700.0] {
            assert!(
                !soundtrack.gathered(flicker),
                "the scramble was played {flicker} times"
            );
        }
        // The next ball to arrive is its own sound.
        assert!(soundtrack.gathered(2_654_400.0));
        // And the strike clock is untouched by any of it: the lookahead arms
        // a contact up to 150 ms ahead, and an arrival inside that window is
        // a different event.
        assert!(soundtrack.arm(2_653_700.0));
    }

    /// A ball with no pace on it did not arrive at anybody — he picked it up.
    /// The weight would be zero and the cue would still be audible, because
    /// every knock has a floor under it.
    #[test]
    fn a_ball_with_no_pace_on_it_did_not_arrive() {
        let mut tracks = recording(
            run((100.0, 30.0), (100.4, 30.0), 0.0),
            run((100.1, 30.0), (100.5, 30.0), 0.0),
        );
        let mut soundtrack = Soundtrack {
            holder: Some(3),
            carried: Vec3::new(0.4, 0.0, 0.0),
            ..Default::default()
        };
        assert!(
            soundtrack
                .possession(0.0, &ball(0.4), &mut tracks)
                .is_none(),
            "a man walking onto a dead ball was played as a reception"
        );
        assert_eq!(soundtrack.holder, Some(7), "it is his ball all the same");
    }

    /// The lookahead reports the same coming kick on every frame until the
    /// playhead reaches it, and the possession backstop sees the same pass
    /// from the other side. It has to be played once.
    #[test]
    fn one_pass_is_one_sound_however_many_paths_saw_it() {
        let mut soundtrack = Soundtrack::default();
        // The frames a strike 120 ms away is visible on, as the playhead
        // closes: the instant it lands on stays put, give or take a probe.
        let sightings = [(0.0, 120.0), (30.0, 90.0), (60.0, 62.0), (90.0, 30.0)];
        let mut played = 0;
        for (elapsed, delay) in sightings {
            if soundtrack.arm(elapsed + delay) {
                played += 1;
            }
        }
        assert_eq!(played, 1, "the same strike was played {played} times");
        // The backstop, firing when the ball actually clears him, is inside
        // the same window and must not add a second.
        assert!(!soundtrack.arm(120.0));
        // The next pass in the move is its own sound.
        assert!(soundtrack.arm(520.0));
    }

    /// A scrub throws the bookkeeping away rather than firing it, and adopts
    /// whoever has the ball where it landed — so the first frame after a jump
    /// is not heard as a reception.
    #[test]
    fn a_seek_adopts_the_world_without_making_a_noise() {
        let mut soundtrack = Soundtrack {
            struck: Some(1_000.0),
            spoken: true,
            holder: Some(3),
            netted: true,
            carried: Vec3::new(20.0, 0.0, 0.0),
            ..Default::default()
        };
        soundtrack.resync(&ball(0.5));
        assert_eq!(soundtrack.struck, None);
        assert!(!soundtrack.spoken);
        assert_eq!(
            soundtrack.holder,
            Some(7),
            "whoever has it where we landed already has it"
        );
        assert!(!soundtrack.netted);
        assert!(
            !soundtrack.departed,
            "the ball is within reach after the seek"
        );
        soundtrack.resync(&ball(8.0));
        assert!(
            soundtrack.departed,
            "a seek into free flight is not a departure"
        );
    }

    /// The pitch's length runs across the picture, and both ends have to land
    /// on opposite sides of it without ever reaching hard left or right.
    #[test]
    fn the_two_goals_are_the_two_sides_of_the_frame() {
        let left = Soundtrack::across(-Field::HALF_LENGTH);
        let right = Soundtrack::across(Field::HALF_LENGTH);
        assert!(left < 0.0 && right > 0.0);
        assert_eq!(left, -right);
        assert!(right < 0.75, "a broadcast mix is nearly mono");
        assert_eq!(Soundtrack::across(0.0), 0.0, "the centre spot is centred");
    }
}
