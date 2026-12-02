use super::event::{Event, Result};
use super::pursuit::Pursuits;
use super::registration::{Counts, Deal, Registry};
use chrono::NaiveDate;
use std::collections::BTreeMap;
use std::path::Path;

impl Pursuits {
    pub fn write(&self, dir: &Path, registry: &Registry, last: NaiveDate) -> Result<()> {
        self.write_leads(dir, registry, last)?;
        self.write_conversions(dir, registry)?;
        self.write_acquisitions(dir, registry)?;
        self.decisions.write(
            dir,
            "decisions.csv",
            &["season", "route", "stage", "decision", "count"],
        )?;
        self.outstanding.write(
            dir,
            "outstanding.csv",
            &["season", "route", "status", "count"],
        )
    }

    fn write_leads(&self, dir: &Path, registry: &Registry, last: NaiveDate) -> Result<()> {
        let mut writer = Event::writer(
            dir,
            "staff-leads.csv",
            &[
                "filed",
                "buyer",
                "player",
                "seller",
                "route",
                "source",
                "staff",
                "kind",
                "last_day",
                "outcome",
                "stages",
                "registration_reason",
                "stage_decisions",
            ],
        )?;
        for lead in &self.leads {
            let stages = lead
                .stages
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(" ");
            let decisions = lead
                .decisions
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect::<Vec<_>>()
                .join(" ");
            let reason = lead
                .registration
                .and_then(|m| registry.moves.get(&m))
                .map_or("", |t| &t.reason);
            let outcome = if lead.outcome == "filed" && (last - lead.day).num_days() > 7 {
                "intake_window_elapsed"
            } else {
                &lead.outcome
            };
            writer.write_record([
                &lead.day.to_string(),
                &lead.buyer.to_string(),
                &lead.player.to_string(),
                &lead.seller.to_string(),
                lead.route,
                &lead.source,
                &lead.staff.to_string(),
                &lead.kind,
                &lead.last_day.to_string(),
                outcome,
                &stages,
                reason,
                &decisions,
            ])?;
        }
        writer.flush()?;
        Ok(())
    }

    fn write_conversions(&self, dir: &Path, registry: &Registry) -> Result<()> {
        let mut counts = Counts::default();
        for lead in &self.leads {
            let season = Event::season(lead.day).to_string();
            let association = registry.association(lead.buyer);
            for stage in lead.stages.keys() {
                counts.add([&season, &association, lead.route, "filed_staff", stage], 1);
            }
        }
        for talk in self.talks.values() {
            let season = Event::season(talk.opened).to_string();
            let association = registry.association(talk.buyer);
            let source = if talk.lead.is_some() {
                "staff"
            } else {
                "other"
            };
            for stage in &talk.stages {
                counts.add([&season, &association, talk.route, source, stage], 1);
            }
        }
        let mut writer = Event::writer(
            dir,
            "conversion.csv",
            &[
                "cohort",
                "association",
                "scope",
                "origin",
                "stage",
                "count",
                "denominator",
                "rate",
            ],
        )?;
        let mut total = Counts::default();
        for (key, n) in &counts.0 {
            let mut k = key.clone();
            k[4] = if k[3] == "filed_staff" {
                "filed"
            } else {
                "approach"
            }
            .to_owned();
            let d = counts.0[&k];
            let mut row = key.clone();
            row.extend([
                n.to_string(),
                d.to_string(),
                (*n as f64 / d as f64).to_string(),
            ]);
            writer.write_record(row)?;
            total.add([&key[0], &key[2], &key[3], &key[4]], *n);
        }
        writer.flush()?;
        total.write(
            dir,
            "stage-totals.csv",
            &["cohort", "scope", "origin", "stage", "count"],
        )
    }

    fn write_acquisitions(&self, dir: &Path, registry: &Registry) -> Result<()> {
        let mut writer = Event::writer(
            dir,
            "acquisitions.csv",
            &[
                "day",
                "player",
                "seller",
                "buyer",
                "kind",
                "fee",
                "reason",
                "route",
                "staff_source",
                "recommended_on",
            ],
        )?;
        let mut market = Counts::default();
        let mut fees = BTreeMap::new();
        for (m, t) in &registry.moves {
            if !m.acquisition(t) {
                continue;
            }
            let route = registry.route(m.buyer, m.seller);
            let lead = self
                .registered
                .get(m)
                .copied()
                .flatten()
                .map(|id| &self.leads[id]);
            writer.write_record([
                m.day.to_string().as_str(),
                &m.player.to_string(),
                &m.seller.to_string(),
                &m.buyer.to_string(),
                m.deal.label(),
                &t.fee.to_string(),
                &t.reason,
                route,
                lead.map_or("", |l| l.source.as_str()),
                &lead.map(|l| l.day.to_string()).unwrap_or_default(),
            ])?;
            let year = Event::season(m.day);
            let season = year.to_string();
            market.add([&season, m.deal.label(), route, "total"], 1);
            if m.deal == Deal::Permanent {
                *fees.entry(year).or_insert(0.0) += t.fee;
                if t.fee > 0.0 {
                    market.add([&season, "permanent", route, "paid"], 1);
                    if t.reason == "signing_reason_staff_recommendation" {
                        market.add([&season, "permanent", route, "staff_reason"], 1);
                    }
                    if lead.is_some() {
                        market.add([&season, "permanent", route, "staff_origin"], 1);
                    }
                }
            }
        }
        writer.flush()?;
        market.write(
            dir,
            "market.csv",
            &["registration_season", "kind", "route", "measure", "count"],
        )?;
        let mut writer = Event::writer(
            dir,
            "season-fees.csv",
            &["registration_season", "permanent_fees_usd"],
        )?;
        for (year, n) in fees {
            writer.write_record([year.to_string(), n.to_string()])?;
        }
        writer.flush()?;
        Ok(())
    }
}
