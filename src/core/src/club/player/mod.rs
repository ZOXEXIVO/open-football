pub mod ability;
pub mod calculators;
pub mod condition;
pub mod contract;
pub mod development;
pub mod events;
pub mod generators;
pub mod happiness;
pub mod injury;
pub mod lifecycle;
pub mod mailbox;
pub mod maturation;
pub mod mind;
pub mod model;
pub mod personality;
pub(crate) mod tick;

pub use tick::{PlayerSystem, PlayerTickContext, PlayerTickOptions};
pub mod squad;
pub mod statistics;
pub mod training;
pub mod transfer;

// Preserve `crate::club::player::{module}` paths for files that moved into
// the new grouping folders.
pub use ability::{attributes, position, position_weights, registry, skills, traits};
pub use condition::load;
pub use contract::agent;
pub use events::{
    AwardReputationInput, AwardReputationKind, AwardTimelineEntry, PlayerAwardsCount,
};
pub use mind::{
    ActorAccount, ActorKind, ActorRef, AttributionLedger, ConsolidationReport, EncodingInputs,
    EpisodeDomain, EpisodeKind, EpochDay, FactClaim, MemoryCensus, MemoryContext, MindClock,
    MindEpisode, MindJournal, MindMemory, MindNote, MindNoteKind, MindOrgans, MindTickContext,
    MindTickReport, PlayerMind, RecallContext, RecallCue, RecallResult, SemanticFact,
};
pub use model::{PlayerGrowth, PlayerUsage};
pub use model::{builder, collection, growth, player, result};
pub use personality::{adaptation, behaviour_config, decisions, interaction, language, rapport};
pub use squad::{plan, status};
pub use transfer::free;

pub use attributes::*;
pub use builder::*;
pub use calculators::*;
pub use collection::*;
pub use contract::*;
pub use decisions::*;
pub use generators::*;
pub use happiness::*;
pub use injury::*;
pub use interaction::*;
pub use language::*;
pub use lifecycle::*;
pub use load::*;
pub use mailbox::*;
pub use plan::*;
pub use player::*;
pub use position::*;
pub use position_weights::*;
pub use rapport::*;
pub use result::*;
pub use skills::*;
pub use statistics::*;
pub use status::*;
pub use training::*;
pub use traits::*;
