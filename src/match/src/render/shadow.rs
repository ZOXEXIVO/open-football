use super::asset::Handle;
use super::batch::Appearance;
use super::batch::DrawList;
use super::geometry::Geometry;
use super::material::{Alpha, Material};
use super::mesh::Mesh;
use super::program::{Program, Source};
use super::surface::Surface;
use super::target::{Attachment, Framebuffer};
use super::upload::Map;
use super::{Held, Tier};
use crate::art::textures::Textures;
use glam::camera::rh::{proj::opengl::orthographic, view::look_at_mat4};
use glam::{Mat4, Quat, UVec2, Vec2, Vec3};
use js_sys::Array;
use std::f32::consts::FRAC_PI_2;
use wasm_bindgen::JsValue;
use web_sys::WebGl2RenderingContext as Gl;

pub const SUN: Vec3 = Vec3::new(-0.74, -1., 0.46);

/// One orthographic sun map. Contact patches remain active on both tiers.
pub struct Shadow {
    target: Framebuffer,
    depth: Attachment,
    side: u32,
    pub projection: Mat4,
}

impl Shadow {
    pub const SOURCE: Source<'static> = Source {
        label: "directional shadow",
        vertex: include_str!("shaders/scene.vert"),
        fragment: include_str!("shaders/shadow.frag"),
    };

    pub fn resolution(tier: Tier, limit: u32) -> u32 {
        match (tier, limit) {
            (Tier::Multisampled, 4096..) => 4096,
            (Tier::Multisampled, 2048..) => 2048,
            _ => 0,
        }
    }

    pub fn fit(
        slot: &mut Option<Self>,
        surface: &Surface,
        tier: Tier,
        limit: u32,
    ) -> Result<(), JsValue> {
        let side = Self::resolution(tier, limit.min(surface.limit));
        if slot.as_ref().map_or(0, |map| map.side) == side {
            return Ok(());
        }
        *slot = None;
        if side == 0 {
            return Ok(());
        }
        let gl = &surface.gl;
        let target = Framebuffer::new(gl)?;
        let depth = Attachment::new(gl, UVec2::splat(side), true)?;
        gl.draw_buffers(&Array::of1(&Gl::NONE.into()));
        gl.read_buffer(Gl::NONE);
        target.check()?;
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        surface.check("preparing shadow map")?;
        let view = look_at_mat4(-SUN.normalize() * 134., Vec3::ZERO, Vec3::Y);
        let projection = orthographic(-67., 67., -67., 67., 0., 268.) * view;
        *slot = Some(Self {
            target,
            depth,
            side,
            projection,
        });
        Ok(())
    }

    pub fn begin(&self, gl: &Gl, program: &Program) -> Result<(), JsValue> {
        self.target.bind(Gl::FRAMEBUFFER);
        gl.viewport(0, 0, self.side as i32, self.side as i32);
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_func(Gl::LESS);
        gl.depth_mask(true);
        gl.clear_depth(1.);
        gl.clear(Gl::DEPTH_BUFFER_BIT);
        gl.disable(Gl::BLEND);
        gl.disable(Gl::SAMPLE_ALPHA_TO_COVERAGE);
        program.bind();
        gl.uniform_matrix4fv_with_f32_array(
            Some(&program.uniform("viewProjection")?),
            false,
            &self.projection.to_cols_array(),
        );
        gl.uniform1i(Some(&program.uniform("skinned")?), 0);
        gl.uniform1i(Some(&program.uniform("albedo")?), 0);
        Ok(())
    }

    pub fn draw(
        surface: &Surface,
        program: &Program,
        draws: &mut DrawList,
        kind: Held,
    ) -> Result<(), JsValue> {
        draws.draw_if(
            surface,
            kind,
            |m| m.casts_shadow && m.alpha != Alpha::Blend,
            |m| Self::material(&surface.gl, program, m),
        )
    }

    fn material(gl: &Gl, program: &Program, material: &Material<Map>) -> Result<(), JsValue> {
        if material.double_sided {
            gl.disable(Gl::CULL_FACE);
        } else {
            gl.enable(Gl::CULL_FACE);
        }
        let cutoff = match material.alpha {
            Alpha::Mask(value) => value,
            Alpha::Coverage => 0.05,
            _ => -1.,
        };
        let texture: Option<&Handle<Map>> = material.albedo.as_ref();
        if let Some(texture) = texture {
            texture.bind(0);
        }
        gl.uniform1i(
            Some(&program.uniform("textured")?),
            texture.is_some() as i32,
        );
        gl.uniform1f(Some(&program.uniform("cutoff")?), cutoff);
        Ok(())
    }

    pub fn bind(&self, gl: &Gl, program: &Program) -> Result<(), JsValue> {
        gl.active_texture(Gl::TEXTURE4);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&self.depth.object));
        gl.uniform_matrix4fv_with_f32_array(
            Some(&program.uniform("sunProjection")?),
            false,
            &self.projection.to_cols_array(),
        );
        gl.uniform1f(
            Some(&program.uniform("shadowTexel")?),
            1. / self.side as f32,
        );
        Ok(())
    }
}

pub struct Contact {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl Contact {
    pub fn patch(surface: &Surface) -> Result<(Handle<Geometry>, Appearance), JsValue> {
        let material = Handle::new(Material {
            albedo: Some(Map::upload(
                surface,
                Held::Sheets,
                Textures::contact_patch(),
            )?),
            color: [0., 0., 0., 0.40],
            alpha: Alpha::Blend,
            unlit: true,
            casts_shadow: false,
            ..Default::default()
        });
        let quad = Geometry::upload(surface, Held::Ground, &Mesh::panel(), &[])?;
        Ok((quad, material))
    }

    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
            * Mat4::from_rotation_x(-FRAC_PI_2)
    }

    pub fn offset() -> Vec2 {
        Vec2::new(SUN.x, SUN.z) / -SUN.y
    }

    pub fn ball(position: Vec3) -> Self {
        let altitude = position.y.max(0.);
        let offset = Self::offset() * altitude;
        let spread = 0.51 * (1. + (altitude * 0.16).min(1.));
        Self {
            translation: Vec3::new(position.x + offset.x, 0.02, position.z + offset.y),
            rotation: Quat::IDENTITY,
            scale: Vec3::new(spread, 1., spread),
        }
    }

    pub fn player(position: Vec3, stature: f32, lift: f32) -> Self {
        let direction = Self::offset();
        let offset = direction * (stature * 0.34 + lift);
        let spread = 1.32 * 0.79 * (1. + 0.38 * lift.min(1.2));
        Self {
            translation: Vec3::new(position.x + offset.x, 0.018, position.z + offset.y),
            rotation: Quat::from_rotation_y(direction.x.atan2(direction.y)),
            scale: Vec3::new(
                spread,
                1.,
                spread * (1. + direction.length_squared()).sqrt(),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sun_maps_follow_the_tier_and_device_limit() {
        assert_eq!(Shadow::resolution(Tier::Multisampled, 8192), 4096);
        assert_eq!(Shadow::resolution(Tier::Multisampled, 3000), 2048);
        assert_eq!(Shadow::resolution(Tier::Multisampled, 1024), 0);
        assert_eq!(Shadow::resolution(Tier::PostProcessed, 8192), 0);
    }

    #[test]
    fn projected_contacts_follow_height_and_stay_above_the_paint() {
        let base = Vec3::new(1., 0., 2.);
        let floor = Contact::ball(base);
        let flying = Contact::ball(base + Vec3::Y * 2.);
        assert_eq!(floor.translation, Vec3::new(1., 0.02, 2.));
        assert!(
            flying
                .translation
                .abs_diff_eq(Vec3::new(-0.48, 0.02, 2.92), 1e-5)
        );
        assert!(flying.scale.x > floor.scale.x);
        let standing = Contact::player(base, 1.79, 0.);
        let leaping = Contact::player(base, 1.79, 0.5);
        let delta = leaping.translation - standing.translation;
        assert!(delta.abs_diff_eq(Vec3::new(-0.37, 0., 0.23), 1e-5));
        assert_eq!(leaping.translation.y, 0.018);
        assert!(leaping.scale.z > standing.scale.z);
    }
}
