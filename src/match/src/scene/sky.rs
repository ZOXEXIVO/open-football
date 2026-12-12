//! A daylight sky carried with the lens, outside the shadow pass.

use crate::art::textures::Textures;
use crate::scene::pitch::Pitch;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::mesh::Mesh;
use std::f32::consts::FRAC_PI_2;

#[derive(Component)]
pub struct Sky;

impl Sky {
    /// How far off the lens the dome sits.
    ///
    /// It is not a distance to anything — the dome is carried by the camera, so
    /// this only has to clear the scene and stay inside the far plane. The
    /// stands are at most ~110 m from a lens that may itself be 200 m out, and
    /// the projection's far plane is 1000 m; 400 sits comfortably between.
    const RADIUS: f32 = 400.0;

    pub fn spawn(
        mut commands: Commands,
        mut meshes: ResMut<Assets<Mesh>>,
        mut materials: ResMut<Assets<StandardMaterial>>,
        mut images: ResMut<Assets<Image>>,
    ) {
        let gradient = Textures::sky(&mut images, Pitch::SUN);
        let shell = materials.add(StandardMaterial {
            base_color_texture: Some(gradient),
            // The texture already carries sky radiance and atmospheric haze.
            unlit: true,
            fog_enabled: false,
            // The lens is inside the sphere, so what faces it is the back of
            // every triangle and the default cull would discard the lot.
            cull_mode: None,
            ..default()
        });

        commands.spawn((
            Sky,
            NotShadowCaster,
            Mesh3d(meshes.add(Sphere::new(Self::RADIUS).mesh().uv(32, 24))),
            MeshMaterial3d(shell),
            // Bevy's UV sphere is built around the z axis — v runs from the
            // +Z pole to the −Z one — and the gradient is written zenith-first,
            // so the mesh is stood upright here rather than the texture being
            // authored sideways to compensate.
            Transform::from_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
        ));
    }

    /// Keeps the dome centred on the lens.
    ///
    /// A sky is at infinity: it may turn as the camera turns, but it must not
    /// slide as the camera moves, or flying down the touchline drags the
    /// horizon along like a painted backdrop on rails. Carrying it means the
    /// horizon also stays at eye level, which is where a horizon is.
    pub fn follow_lens(
        lens: Single<&Transform, (With<Camera3d>, Without<Sky>)>,
        mut dome: Single<&mut Transform, (With<Sky>, Without<Camera3d>)>,
    ) {
        // Only on a change. The dome is a 1,536-triangle shell and the write
        // is cheap, but the write is not what costs: `Transform` is
        // change-detected, so an unconditional one puts the sky through
        // transform propagation and re-uploads its uniform on every frame of
        // a replay watched from a camera that has not moved since kickoff.
        if dome.translation != lens.translation {
            dome.translation = lens.translation;
        }
    }
}
