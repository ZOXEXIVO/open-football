/// Numeric primitives shared across simulation domains.
pub struct NumericUtils;

impl NumericUtils {
    /// Hermite smoothstep between two edges; `edge0 > edge1` inverts it.
    ///
    /// Used wherever a skill or distance should fade across a band rather
    /// than flip at a hard threshold.
    #[inline]
    pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
        if (edge0 - edge1).abs() < f32::EPSILON {
            return if x < edge0 { 0.0 } else { 1.0 };
        }
        let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothstep_fades_between_its_edges_and_inverts_when_reversed() {
        assert_eq!(NumericUtils::smoothstep(0.0, 1.0, -1.0), 0.0);
        assert_eq!(NumericUtils::smoothstep(0.0, 1.0, 2.0), 1.0);
        assert_eq!(NumericUtils::smoothstep(0.0, 1.0, 0.5), 0.5);
        assert_eq!(NumericUtils::smoothstep(1.0, 0.0, 0.25), 0.84375);
    }
}
