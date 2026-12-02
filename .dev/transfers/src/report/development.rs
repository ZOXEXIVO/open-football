use super::event::{Event, Result};
use super::registration::{Counts, Deal, Movement, Registry};
use chrono::NaiveDate;
use core::transfers::pipeline::RecruitmentHorizon;
use std::collections::HashMap;
use std::path::Path;

struct Evidence {
    day: NaiveDate,
    request: u32,
    route: String,
    age: u32,
    min: u32,
    max: u32,
    level: u8,
    ceiling: u8,
    growth: f64,
    minutes: Option<f64>,
    role: String,
    placement: bool,
}

impl Evidence {
    fn in_range(&self) -> bool {
        (self.min..=self.max).contains(&self.age)
    }
    fn supports(&self, deal: Deal) -> bool {
        let route = match deal {
            Deal::Loan => self.route.ends_with("loan"),
            Deal::Permanent => self.route == "permanent",
            Deal::Free => matches!(self.route.as_str(), "free" | "pre_contract"),
        };
        let playing = self.minutes.is_some_and(|s| s > 0.25)
            || self.placement
            || matches!(self.role.as_str(), "Rotation" | "Starter" | "KeyPlayer");
        let projection =
            RecruitmentHorizon::Development.expected_level(self.level, self.ceiling, 0.5);
        route
            && playing
            && (self.growth >= 1.0
                || (self.in_range() && projection >= f32::from(self.level) + 1.0))
    }
}

#[derive(Default)]
pub(super) struct Development {
    cases: HashMap<(u32, u32), Vec<Evidence>>,
    agreements: HashMap<Movement, (NaiveDate, u32)>,
}

impl Development {
    pub fn observe(&mut self, e: &Event<'_>) -> Result<()> {
        if e.kind == "development_case" {
            let item = Evidence {
                day: e.date("day")?,
                request: e.id("request")?,
                route: e.get("route")?.to_owned(),
                age: e.id("age")?,
                min: e.id("min")?,
                max: e.id("max")?,
                level: e.get("level")?.parse()?,
                ceiling: e.get("ceiling")?.parse()?,
                growth: e.number("growth")?,
                minutes: e.optional("minutes").map(str::parse).transpose()?,
                role: e.optional("role").unwrap_or_default().to_owned(),
                placement: e.optional("placement") == Some("true"),
            };
            self.cases
                .entry((e.id("buyer")?, e.id("player")?))
                .or_default()
                .push(item);
        } else if e.kind == "talk"
            && e.get("status")? == "Accepted"
            && e.get("reason")? == "signing_reason_development_signing"
            && let Some(request) = e.request()?
        {
            self.agreements.insert(
                Movement::from_event(
                    e,
                    if e.get("loan")? == "true" {
                        Deal::Loan
                    } else {
                        Deal::Permanent
                    },
                )?,
                (e.date("opened")?, request),
            );
        }
        Ok(())
    }

    fn evidence(&self, movement: &Movement) -> Option<&Evidence> {
        // A negotiation distinguishes a loan from a purchase. The history
        // can classify a completed zero-fee purchase as a free signing.
        let agreement = self.agreements.get(&Movement {
            deal: if movement.deal == Deal::Loan {
                Deal::Loan
            } else {
                Deal::Permanent
            },
            ..*movement
        });
        self.cases
            .get(&(movement.buyer, movement.player))?
            .iter()
            .rev()
            .find(|c| {
                c.day <= movement.day
                    && c.supports(movement.deal)
                    && agreement.is_none_or(|(opened, r)| c.day <= *opened && c.request == *r)
            })
    }

    pub fn write(&self, dir: &Path, registry: &Registry) -> Result<String> {
        let mut totals = Counts::default();
        let mut unsupported = 0;
        let mut exceptions = 0;
        let mut w = Event::writer(
            dir,
            "development-evidence.csv",
            &[
                "registration",
                "player",
                "buyer",
                "kind",
                "source_age",
                "evidence_day",
                "request",
                "route",
                "decision_age",
                "min",
                "max",
                "level",
                "ceiling",
                "growth",
                "minutes",
                "role",
                "placement",
                "age_exception",
                "supported",
            ],
        )?;
        for (m, t) in &registry.moves {
            if !m.acquisition(t) || t.reason != "signing_reason_development_signing" {
                continue;
            }
            let age = registry
                .imports
                .get(&m.player)
                .and_then(|i| i.birth)
                .and_then(|dob| m.day.years_since(dob));
            let kind = m.deal.label();
            let origin = if m.seller == 0 {
                "free_pool"
            } else {
                registry.route(m.buyer, m.seller)
            };
            Self::count_age(&mut totals, kind, origin, age);
            let mut row = vec![
                m.day.to_string(),
                m.player.to_string(),
                m.buyer.to_string(),
                kind.to_owned(),
                age.map(|x| x.to_string()).unwrap_or_default(),
            ];
            if let Some(e) = self.evidence(m) {
                exceptions += u32::from(!e.in_range());
                row.extend([
                    e.day.to_string(),
                    e.request.to_string(),
                    e.route.clone(),
                    e.age.to_string(),
                    e.min.to_string(),
                    e.max.to_string(),
                    e.level.to_string(),
                    e.ceiling.to_string(),
                    e.growth.to_string(),
                    e.minutes.map(|s| s.to_string()).unwrap_or_default(),
                    e.role.clone(),
                    e.placement.to_string(),
                    (!e.in_range()).to_string(),
                    "true".to_owned(),
                ]);
            } else {
                unsupported += 1;
                row.resize(18, String::new());
                row.push(
                    if self.cases.is_empty() {
                        "unobserved"
                    } else {
                        "false"
                    }
                    .to_owned(),
                );
            }
            w.write_record(row)?;
        }
        w.flush()?;
        totals.write(
            dir,
            "development-counts.csv",
            &["kind", "route", "measure", "count"],
        )?;
        if self.cases.is_empty() {
            return Ok("Development decision evidence was not recorded in this capture.".into());
        }
        Ok(format!(
            "development unsupported={unsupported} supported_age_exceptions={exceptions}"
        ))
    }

    fn count_age(totals: &mut Counts, kind: &str, origin: &str, age: Option<u32>) {
        for route in ["all_routes", origin] {
            totals.add([kind, route, "all"], 1);
            if let Some(age) = age {
                totals.add([kind, route, "known_source_birth"], 1);
                totals.add([kind, route, "age_30_plus"], u64::from(age >= 30));
                totals.add([kind, route, "age_35_plus"], u64::from(age >= 35));
            } else {
                totals.add([kind, route, "missing_source_birth"], 1);
            }
        }
    }
}
