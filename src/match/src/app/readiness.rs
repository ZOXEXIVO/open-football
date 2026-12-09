use crate::app::bringup::Bringup;
use crate::app::browser::Browser;
use crate::players::body::Flesh;
use bevy::asset::UntypedAssetId;
use bevy::core_pipeline::core_3d::Opaque3d;
use bevy::prelude::*;
use bevy::render::render_phase::ViewBinnedRenderPhases;
use bevy::render::render_resource::{CachedPipelineState, PipelineCache};
use bevy::render::view::window::ExtractedWindow;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy::shader::ShaderCacheError;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};
use wasm_bindgen::JsValue;

#[derive(Clone, Default, Resource)]
pub(crate) struct RenderReadiness(Arc<AtomicU8>);

impl RenderReadiness {
    const STADIUM: u8 = 1;
    const SQUAD: u8 = 2;
    const FAILED: u8 = 4;

    pub fn stadium(&self) -> bool {
        self.0.load(Ordering::Acquire) & Self::STADIUM != 0
    }

    pub fn squad(&self) -> bool {
        self.0.load(Ordering::Acquire) & Self::SQUAD != 0
    }

    pub fn failed(&self) -> bool {
        self.0.load(Ordering::Acquire) & Self::FAILED != 0
    }

    fn report_failure(&self, cache: &PipelineCache) -> bool {
        let error = cache
            .pipelines()
            .find_map(|pipeline| match &pipeline.state {
                CachedPipelineState::Err(
                    error @ (ShaderCacheError::CreateShaderModule(_)
                    | ShaderCacheError::ProcessShaderError(_)),
                ) => Some(error),
                _ => None,
            });
        if let Some(error) = error {
            self.0.fetch_or(Self::FAILED, Ordering::Release);
            Browser::dispatch("match-viewer-error", &JsValue::from_str(&error.to_string()));
            return true;
        }
        false
    }
}

impl Plugin for RenderReadiness {
    fn build(&self, app: &mut App) {
        let readiness = Self::default();
        app.insert_resource(readiness.clone());
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .insert_resource(readiness)
                .init_resource::<OpeningDraw>()
                .add_systems(ExtractSchedule, OpeningDraw::extract)
                .add_systems(Render, OpeningDraw::complete.in_set(RenderSystems::Cleanup));
        }
    }
}

#[derive(Default, Resource)]
struct OpeningDraw {
    loading: bool,
    stadium_built: bool,
    players: HashSet<UntypedAssetId>,
}

impl OpeningDraw {
    fn extract(
        mut draw: ResMut<Self>,
        readiness: Res<RenderReadiness>,
        bringup: Extract<Res<Bringup>>,
        players: Extract<Query<(&Mesh3d, &InheritedVisibility), With<Flesh>>>,
    ) {
        draw.loading = !bringup.ready();
        draw.stadium_built = bringup.stadium_built();
        draw.players.clear();
        if !readiness.squad() && draw.stadium_built {
            draw.players.extend(
                players
                    .iter()
                    .filter(|(_, visible)| visible.get())
                    .map(|(mesh, _)| mesh.0.id().untyped()),
            );
        }
    }

    fn complete(
        draw: Res<Self>,
        readiness: Res<RenderReadiness>,
        windows: Query<&ExtractedWindow>,
        views: Res<ViewBinnedRenderPhases<Opaque3d>>,
        cache: Res<PipelineCache>,
    ) {
        if !draw.loading || readiness.failed() || readiness.report_failure(&cache) {
            return;
        }
        if !draw.stadium_built
            || readiness.squad()
            || !windows.iter().any(|window| !window.needs_initial_present)
            || cache.waiting_pipelines().next().is_some()
        {
            return;
        }
        let mut flags = RenderReadiness::STADIUM;
        if views.values().any(|phase| {
            phase
                .batchable_meshes
                .keys()
                .chain(phase.unbatchable_meshes.keys())
                .any(|(batch, mesh)| {
                    draw.players.contains(&mesh.asset_id)
                        && cache.get_render_pipeline(batch.pipeline).is_some()
                })
        }) {
            flags |= RenderReadiness::SQUAD;
        }
        readiness.0.fetch_or(flags, Ordering::Release);
    }
}
