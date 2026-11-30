//! The inputs which must agree before two world censuses can be compared.
#[path = "backing.rs"]
mod backing;
use chrono::NaiveDate;
use core::MatchRuntime;
use core::simulator::CountryWorkers;
use core::utils::random::engine::RandomEngine;
use rayon::{ThreadPoolBuilder, current_num_threads};
use sha2::{Digest, Sha256};
use std::fmt::Write;
use std::num::NonZeroUsize;

#[derive(Default)]
pub struct CensusRun {
    seed: Option<u64>,
    workers: Option<NonZeroUsize>,
    parallel: bool,
    pub arguments: Vec<String>,
}

impl CensusRun {
    pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Self, String> {
        let mut run = Self::default();
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            if arg == "--parallel" {
                run.parallel = true;
                continue;
            }
            let (name, inline) = arg
                .split_once('=')
                .map_or((arg.as_str(), None), |(k, v)| (k, Some(v)));
            if !matches!(name, "--seed" | "--threads") {
                run.arguments.push(arg);
                continue;
            }
            let value = inline
                .map(str::to_owned)
                .or_else(|| args.next())
                .ok_or_else(|| format!("{name} requires a value"))?;
            match name {
                "--seed" => {
                    let seed = value.parse().map_err(|_| format!("invalid seed {value}"))?;
                    run.seed = Some(seed);
                }
                _ => {
                    run.workers = Some(
                        value
                            .parse()
                            .map_err(|_| format!("invalid worker count {value}"))?,
                    )
                }
            }
        }
        if run.parallel {
            let seed = run.seed.get_or_insert(7);
            if *seed == 0 {
                return Err("--parallel requires a nonzero seed".to_owned());
            }
            if run.workers.is_none() {
                run.workers = Some(std::thread::available_parallelism().map_err(|e| {
                    format!("could not determine CPU count ({e}), pass --threads N")
                })?);
            }
        }
        Ok(run)
    }

    pub fn apply(&self) {
        if let Err(error) = backing::CensusHeap::configure() {
            eprintln!("Could not configure the census heap: {error}");
            std::process::exit(2);
        }
        if let Some(workers) = self.workers {
            let global_workers = if self.parallel { 1 } else { workers.get() };
            ThreadPoolBuilder::new()
                .num_threads(global_workers)
                .build_global()
                .expect("the census configures the worker pool before world generation");
            MatchRuntime::init_engine_pool(global_workers);
        }
        if let Some(seed) = self.seed {
            RandomEngine::set_seed(seed);
        }
        if self.parallel && let Some(workers) = self.workers {
            CountryWorkers::configure(workers).expect("configuring parallel country simulation");
        }
    }

    pub fn report(&self, opening: NaiveDate) {
        let revision = Self::hex(&Sha256::digest(include_bytes!(
            "../../src/database/src/data/database.db"
        )));
        let seed = self
            .seed
            .map_or_else(|| "unpinned".to_owned(), |s| s.to_string());
        let country_workers = CountryWorkers::count();
        let execution = if country_workers.is_some() { " protocol=country-v1" } else { "" };
        println!(
            "census database_sha256={revision} opening={opening} seed={seed} world_workers={} match_workers={} match_stub={}{execution}",
            country_workers.unwrap_or_else(current_num_threads),
            MatchRuntime::engine_pool().num_threads(),
            cfg!(feature = "match-stub")
        );
    }

    pub fn hex(bytes: &[u8]) -> String {
        bytes
            .iter()
            .fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
                write!(&mut text, "{byte:02x}").expect("writing to a string");
                text
            })
    }
}

#[cfg(test)]
mod tests {
    use super::CensusRun;

    #[test]
    fn parallel_runs_accept_a_worker_budget_and_leave_census_options_in_order() {
        let run = CensusRun::parse(
            ["2", "--threads=4", "--parallel", "--seed", "17", "--guard-observers"]
                .map(str::to_owned),
        )
        .unwrap();
        assert_eq!(run.workers.unwrap().get(), 4);
        assert_eq!(run.seed, Some(17));
        assert_eq!(run.arguments, ["2", "--guard-observers"]);
        assert!(run.parallel);
    }

    #[test]
    fn parallel_runs_default_to_the_available_cpus_and_a_replayable_seed() {
        let run = CensusRun::parse(["--parallel".to_owned()]).unwrap();
        assert_eq!(run.workers.unwrap(), std::thread::available_parallelism().unwrap());
        assert_eq!(run.seed, Some(7));
        assert!(CensusRun::parse(["--parallel", "--seed=0"].map(str::to_owned)).is_err());
        assert!(CensusRun::parse(["--parallel", "--threads=0"].map(str::to_owned)).is_err());
        assert!(!CensusRun::parse(["--threads=1".to_owned()]).unwrap().parallel);
    }
}
