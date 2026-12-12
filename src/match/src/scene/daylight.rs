//! Daylight and the single directional depth texture supported by WebGL2.

use crate::app::bill::{Held, MemoryBill};
use crate::app::quality::{Quality, Tier};
use crate::scene::pitch::Pitch;
use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap};
use bevy::prelude::*;
use bevy::render::renderer::RenderDevice;
use bevy::shader::Source;

#[derive(Component)]
pub(crate) struct Daylight;

impl Daylight {
    // At the broadcast distance this covers the far sideline and both goals.
    // One cascade keeps a single depth pass even during a camera flight.
    const REACH: f32 = 134.0;

    /// Specialise the embedded Bevy light list before the render world
    /// sees it. The match has no local lights, probes, decals or volumes.
    /// A dynamic list still compiles every one of those branches per surface.
    pub fn sunlight_only(mut shaders: ResMut<Assets<Shader>>, mut installed: Local<bool>) {
        if *installed {
            return;
        }
        let library = shaders.iter().find_map(|(id, shader)| {
            shader
                .path
                .ends_with("bevy_pbr/render/clustered_forward.wesl")
                .then_some(id)
        });
        if let Some(id) = library
            && let Some(mut shader) = shaders.get_mut(id)
        {
            shader.source = Source::Wesl(include_str!("daylight/clustered_forward.wesl").into());
            *installed = true;
        }
    }

    fn resolution(tier: Tier, limit: u32) -> usize {
        match (tier, limit) {
            (Tier::Multisampled, 4096..) => 4096,
            (Tier::Multisampled, 2048..) => 2048,
            _ => 1,
        }
    }

    pub(crate) fn account(size: usize) {
        let bytes = if size == 1 { 0 } else { size * size * 4 };
        MemoryBill::hold(Held::Shadows, bytes);
    }

    fn sun(shadows: bool) -> DirectionalLight {
        DirectionalLight {
            color: Color::srgb(1.0, 0.966, 0.892),
            illuminance: 10_400.0,
            shadow_maps_enabled: shadows,
            shadow_depth_bias: 0.008,
            shadow_normal_bias: 1.15,
            ..default()
        }
    }

    pub fn spawn(
        mut commands: Commands,
        quality: Res<Quality>,
        device: Option<Res<RenderDevice>>,
        mut map: ResMut<DirectionalLightShadowMap>,
    ) {
        let limit = device.map_or(0, |device| device.limits().max_texture_dimension_2d);
        map.size = Self::resolution(quality.tier(), limit);
        Self::account(map.size);
        commands.spawn((
            Self,
            Self::sun(map.size > 1),
            CascadeShadowConfigBuilder {
                num_cascades: 1,
                maximum_distance: Self::REACH,
                ..default()
            }
            .build(),
            Transform::IDENTITY.looking_at(Pitch::SUN, Vec3::Y),
        ));
    }

    // The automatic quality ladder only moves down. Keep the existing
    // contact patches when dropping the extra pass during play.
    pub fn adapt(
        quality: Res<Quality>,
        mut map: ResMut<DirectionalLightShadowMap>,
        mut sun: Query<&mut DirectionalLight, With<Self>>,
    ) {
        if map.size > 1
            && quality.tier() == Tier::PostProcessed
            && let Ok(mut light) = sun.single_mut()
        {
            Self::release(&mut map, &mut light);
        }
    }

    fn release(map: &mut DirectionalLightShadowMap, light: &mut DirectionalLight) {
        light.shadow_maps_enabled = false;
        map.size = 1;
        Self::account(map.size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daylight_respects_texture_limits_and_releases_the_pass_on_downgrade() {
        assert_eq!(Daylight::resolution(Tier::Multisampled, 8192), 4096);
        assert_eq!(Daylight::resolution(Tier::Multisampled, 3072), 2048);
        assert_eq!(Daylight::resolution(Tier::Multisampled, 1024), 1);
        assert_eq!(Daylight::resolution(Tier::PostProcessed, 8192), 1);
        let mut map = DirectionalLightShadowMap { size: 4096 };
        let mut light = Daylight::sun(true);
        Daylight::account(map.size);
        assert!(light.shadow_maps_enabled);
        assert_eq!(MemoryBill::of(Held::Shadows), 64 * 1024 * 1024);
        Daylight::release(&mut map, &mut light);
        assert!(!light.shadow_maps_enabled);
        assert_eq!(map.size, 1);
        assert_eq!(MemoryBill::of(Held::Shadows), 0);
    }
}
