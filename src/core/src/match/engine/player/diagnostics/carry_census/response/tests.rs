use super::*;
use crate::r#match::defenders::states::DefenderState;
use crate::r#match::player::state::PlayerState;

fn run() -> VecDeque<Frame> {
    (0..=20)
        .map(|i| {
            let tick = 89_950 + 10 * i;
            let player = Defence {
                id: 1,
                at: Point::new(340.0, 300.0, 0.0),
                velocity: Point::zeros(),
                speed: 0.6,
                accel: 0.01,
                latency: 0,
                cooldown: 0,
                free: true,
                engaging: true,
                decision: Some(Decision {
                    id: 1,
                    owner: 22,
                    tick,
                    before: PlayerState::Defender(DefenderState::Pressing),
                    read: DefensiveDuty::Press,
                    allowed: true,
                    request: None,
                    challenged: false,
                    target: Point::new(310.0, 272.0, 0.0),
                }),
            };
            Frame {
                tick,
                span: 10,
                owner: 22,
                at: Point::new(300.0 + 4.0 * i as f32, 272.0, 0.0),
                direction: 1.0,
                key: Segment {
                    defending: 1,
                    half: 1,
                    quarter_hour: tick / 90_000,
                    wide: false,
                    transition: false,
                },
                press: Some(1),
                saw_owner: true,
                refreshed: tick,
                players: vec![player],
                challenged: false,
            }
        })
        .collect()
}

fn reason(frames: &VecDeque<Frame>, age: u64) -> Cause {
    let o = Opportunity {
        refreshed: true,
        assigned_at: frames[0].tick - age,
        ..Default::default()
    };
    let arrivals: Vec<_> = frames[0]
        .players
        .iter()
        .filter_map(|p| p.meeting(frames).map(|t| (p.id, t)))
        .collect();
    o.classify(frames, &arrivals)
}

#[test]
fn first_missing_step_determines_the_reason() {
    let mut f = run();
    f[0].press = None;
    assert_eq!(reason(&f, 40), Cause::NoAssignment);
    f[0].press = Some(2);
    let mut behind = f[0].players[0];
    behind.id = 2;
    behind.at = Point::new(270.0, 272.0, 0.0);
    behind.speed = 0.3;
    f[0].players.push(behind);
    assert_eq!(reason(&f, 40), Cause::Beaten);
    f[0].press = Some(1);
    f[0].players[0].decision.as_mut().unwrap().read = DefensiveDuty::Mark(33);
    assert_eq!(reason(&f, 40), Cause::LateRead);
    f[0].players[0].decision.as_mut().unwrap().read = DefensiveDuty::Press;
    f[0].players[0].engaging = false;
    assert_eq!(reason(&f, 40), Cause::Refusal);
    f[0].players[0].engaging = true;
    f[1].players[0].at.x += 4.0;
    assert_eq!(reason(&f, 40), Cause::Movement);
    f[1].players[0].at.y -= 6.0;
    assert_eq!(reason(&f, 40), Cause::Closing);
}

#[test]
fn valid_delays_containment_and_lost_duels_are_separate() {
    let mut f = run();
    assert_eq!(reason(&f, 10), Cause::Reaction);
    f[0].players[0].latency = 50;
    assert_eq!(reason(&f, 40), Cause::Reaction);
    f[0].players[0].at = Point::new(310.0, 272.0, 0.0);
    assert_eq!(reason(&f, 40), Cause::Contained);
    f[0].players[0].decision.as_mut().unwrap().challenged = true;
    assert_eq!(reason(&f, 40), Cause::Challenged);
    f[0].players[0].at = Point::zeros();
    assert_eq!(reason(&f, 40), Cause::Unreachable);
    f.truncate(2);
    assert_eq!(reason(&f, 40), Cause::Uncertain);
}

#[test]
fn a_pass_ends_one_unanswered_run_across_a_boundary() {
    let mut census = CarryCensus::default();
    for mut f in run() {
        f.press = None;
        let mut second = f.players[0];
        second.id = 2;
        f.players.push(second);
        census.frames.push_back(f);
    }
    census.released(22);
    let report = census.finish();
    assert_eq!(report.segments.len(), 2);
    let sum = |get: fn(&Counts) -> u64| report.segments.values().map(get).sum::<u64>();
    assert_eq!(sum(|c| c.opportunities), 1);
    assert_eq!(sum(|c| c.unanswered), 1);
    assert_eq!(sum(|c| c.avoidable_ticks), sum(|c| c.reachable_ticks));
    assert_eq!(sum(|c| c.episodes[Cause::NoAssignment as usize]), 1);
    assert_eq!(sum(|c| c.forward_ticks), 200);
    assert_eq!(report.segments.values().next().unwrap().forward_ticks, 50);
    assert_eq!(Counts::default().reachable_ticks, 0);
}

#[test]
fn the_plan_must_have_seen_the_carry_and_the_meeting_must_precede_a_sharp_turn() {
    let mut f = run();
    f[0].saw_owner = false;
    f[0].press = None;
    let mut opportunity = Opportunity::default();
    opportunity.plan(&f[0]);
    assert_eq!(opportunity.classify(&f, &[(1, f[8].tick)]), Cause::Reaction);
    opportunity.plan(&f[1]);
    assert!(opportunity.refreshed);
    f[3].at.y += 15.0;
    assert_eq!(reason(&f, 50), Cause::Uncertain);
}

#[test]
fn a_jockey_can_protect_the_cutback_on_cooldown() {
    let mut f = run();
    let p = &mut f[0].players[0];
    p.at = Point::new(317.0, 272.0, 0.0);
    p.cooldown = 250;
    assert_eq!(reason(&f, 50), Cause::Contained);
    f[0].players[0].at.x = 283.0;
    assert_eq!(reason(&f, 50), Cause::Unreachable);
}
