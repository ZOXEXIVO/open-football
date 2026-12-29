//! Cards count on completed team fixtures. Sanctions retain their own
//! jurisdiction after a transfer or a season change.
use super::CompetitionFamily;
use crate::competitions::rules::Discipline;
use crate::competitions::{AssociationId, CompetitionId, EditionId, FixtureId, ParticipantId};
use crate::r#match::engine::player::events::players::FoulSeverity;
use crate::r#match::engine::result::{CardEvent, CardKind};
use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Default)]
pub struct TeamDiscipline {
    completed: BTreeMap<EditionId, BTreeSet<FixtureId>>,
    // Results without a fixture id carry only a family counter on the
    // player. Remember which side he represented until that absence.
    legacy_bans: Vec<(u32, CompetitionFamily, u32)>,
}

impl TeamDiscipline {
    pub(crate) fn record_legacy_ban(&mut self, player: u32, family: CompetitionFamily, team: u32) {
        self.legacy_bans.push((player, family, team));
    }

    pub(crate) fn serve_legacy_ban(
        &mut self,
        player: u32,
        family: CompetitionFamily,
        team: u32,
        regular: u32,
    ) -> bool {
        let Some(index) = self
            .legacy_bans
            .iter()
            .position(|&(id, scope, _)| id == player && scope == family)
        else {
            // No evidence of a guest appearance, including after a transfer.
            return team == regular;
        };
        if self.legacy_bans[index].2 != team {
            return false;
        }
        self.legacy_bans.remove(index);
        true
    }

    pub fn complete(
        &mut self,
        fixture: FixtureId,
        policy: Discipline,
        threshold: u8,
    ) -> Option<DisciplinaryFixture> {
        if matches!(fixture.edition.competition, CompetitionId::National(_)) {
            return None;
        }
        let matches = self.completed.entry(fixture.edition).or_default();
        if !matches.insert(fixture) {
            return None;
        }
        Some(DisciplinaryFixture {
            fixture,
            policy,
            threshold,
            ordinal: matches.len(),
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct DisciplinaryFixture {
    pub fixture: FixtureId,
    pub policy: Discipline,
    pub threshold: u8,
    pub ordinal: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appeal {
    Enforced,
    Stayed,
    Overturned,
}

#[derive(Clone, Debug)]
pub struct Sanction {
    pub issued: FixtureId,
    pub team_id: u32,
    pub offence: CardKind,
    pub severity: Option<FoulSeverity>,
    pub matches: u8,
    pub appeal: Appeal,
    pub served: Vec<FixtureId>,
}

impl Sanction {
    pub fn remaining(&self) -> u8 {
        if self.appeal == Appeal::Overturned {
            return 0;
        }
        self.matches.saturating_sub(self.served.len() as u8)
    }

    pub fn applies(&self, competition: CompetitionId, authority: AssociationId) -> bool {
        if self.remaining() == 0
            || self.appeal != Appeal::Enforced
            || self.issued.edition.association != authority
        {
            return false;
        }
        let source = self.issued.edition.competition;
        match (source, competition) {
            (
                CompetitionId::DomesticLeague(_) | CompetitionId::DomesticCup(_),
                CompetitionId::DomesticLeague(_) | CompetitionId::DomesticCup(_),
            ) => self.offence != CardKind::Caution || source == competition,
            (CompetitionId::Continental(_), CompetitionId::Continental(_)) => true,
            _ => false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct DisciplinaryRecord {
    cautions: BTreeMap<EditionId, u16>,
    pub sanctions: Vec<Sanction>,
}

impl DisciplinaryRecord {
    pub fn count(&self, edition: EditionId) -> u16 {
        self.cautions.get(&edition).copied().unwrap_or_default()
    }

    pub fn suspended(&self, competition: CompetitionId, authority: AssociationId) -> bool {
        self.sanctions
            .iter()
            .any(|ban| ban.applies(competition, authority))
    }

    pub fn ruling(&mut self, fixture: FixtureId, appeal: Appeal) -> bool {
        let Some(case) = self.sanctions.iter_mut().find(|c| c.issued == fixture) else {
            return false;
        };
        if case.appeal == Appeal::Overturned {
            return false;
        }
        case.appeal = appeal;
        true
    }

    /// The club's completed-fixture ledger calls this once, even when
    /// several cards were reported or a result arrived via a retry.
    pub fn record(&mut self, game: DisciplinaryFixture, cards: &[CardEvent]) -> u8 {
        let Some(offence) = cards.iter().max_by_key(|card| match card.kind {
            CardKind::Caution => 0,
            CardKind::SecondYellow => 1,
            CardKind::DirectRed => 2,
        }) else {
            return 0;
        };
        let matches = match offence.kind {
            CardKind::SecondYellow => 1,
            CardKind::DirectRed => match offence.severity {
                Some(FoulSeverity::Violent) => 3,
                _ => 1,
            },
            CardKind::Caution => {
                let total = self.cautions.entry(game.fixture.edition).or_default();
                *total = total.saturating_add(1);
                match game.policy {
                    Discipline::EnglishLeague if *total == 5 && game.ordinal <= 19 => 1,
                    Discipline::EnglishLeague if *total == 10 && game.ordinal <= 32 => 2,
                    Discipline::EnglishLeague if *total == 15 => 3,
                    Discipline::EnglishLeague => 0,
                    _ => u8::from(total.is_multiple_of(u16::from(game.threshold.max(1)))),
                }
            }
        };
        if matches > 0 {
            self.sanctions.push(Sanction {
                issued: game.fixture,
                team_id: offence.team_id,
                offence: offence.kind,
                severity: offence.severity,
                matches,
                appeal: Appeal::Enforced,
                served: Vec::new(),
            });
        }
        matches
    }

    pub fn serve(&mut self, fixture: FixtureId) -> bool {
        self.serve_if(fixture, |_| true)
    }

    pub(crate) fn serve_for(
        &mut self,
        fixture: FixtureId,
        club: u32,
        team: u32,
        regular: u32,
    ) -> bool {
        self.serve_if(fixture, |ban| {
            // The side that fielded the player retains the obligation
            // across internal moves. At a new club his own side takes it.
            let source = ParticipantId::Club {
                club_id: club,
                team_id: ban.team_id,
            };
            if [ban.issued.home, ban.issued.away].contains(&source) {
                team == ban.team_id
            } else {
                team == regular
            }
        })
    }

    fn serve_if(&mut self, fixture: FixtureId, qualifies: impl Fn(&Sanction) -> bool) -> bool {
        if self.sanctions.iter().any(|s| s.served.contains(&fixture)) {
            return false;
        }
        let Some(ban) = self.sanctions.iter_mut().find(|s| {
            s.issued != fixture
                && s.applies(fixture.edition.competition, fixture.edition.association)
                && qualifies(s)
        }) else {
            return false;
        };
        ban.served.push(fixture);
        true
    }
}
