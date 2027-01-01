use glam::{Mat4, Vec3, Vec4};
use std::array::from_fn;

/// World-space bounds for one draw group, including moving extremities.
#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub fn around(points: impl Iterator<Item = Vec3>, margin: f32) -> Self {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = Vec3::splat(f32::NEG_INFINITY);
        for point in points {
            min = min.min(point);
            max = max.max(point);
        }
        Self {
            min: min - Vec3::splat(margin),
            max: max + Vec3::splat(margin),
        }
    }
}

/// The six WebGL clip planes, expressed in world space once per frame.
pub struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    pub fn new(clip: Mat4) -> Self {
        let w = clip.row(3);
        let planes = from_fn(|i| {
            let axis = clip.row(i / 2);
            if i % 2 == 0 { w + axis } else { w - axis }
        });
        Self { planes }
    }

    pub(crate) fn intersects(&self, bounds: Bounds) -> bool {
        // Reject only if even the corner furthest inside a plane is outside.
        self.planes.iter().all(|plane| {
            let normal = plane.truncate();
            let corner = Vec3::select(normal.cmpge(Vec3::ZERO), bounds.max, bounds.min);
            normal.dot(corner) + plane.w >= 0.
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::camera::rh::{proj::opengl::perspective, view::look_at_mat4};

    #[test]
    fn keeps_straddling_boxes_and_rejects_all_six_outside_directions() {
        let view = Frustum::new(Mat4::IDENTITY);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            for sign in [-1., 1.] {
                let point = axis * (1.25 * sign);
                assert!(view.intersects(Bounds::around([point].into_iter(), 0.25)));
                assert!(!view.intersects(Bounds::around([point].into_iter(), 0.24)));
            }
        }
    }

    #[test]
    fn camera_turns_keep_near_and_partly_visible_groups() {
        let eye = Vec3::new(4., 1., 6.);
        let projection = perspective(0.9, 1.6, 0.2, 50.);
        let view = Frustum::new(projection * look_at_mat4(eye, eye + Vec3::X, Vec3::Y));
        let ahead = eye + 8. * Vec3::X;
        let behind = eye - 5. * Vec3::X;
        let side = ahead + 15. * Vec3::Z;
        assert!(view.intersects(Bounds::around([eye].into_iter(), 1.)));
        assert!(view.intersects(Bounds::around([ahead, side].into_iter(), 0.)));
        assert!(!view.intersects(Bounds::around([behind].into_iter(), 1.)));
        assert!(!view.intersects(Bounds::around([side].into_iter(), 1.)));
    }
}
