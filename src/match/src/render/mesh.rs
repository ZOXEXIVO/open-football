use bytemuck::cast_slice;

/// Independent streams let the net change positions without rewriting its
/// UVs and let the crowd tint a row without touching the seating geometry.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Attribute {
    Position,
    Normal,
    Uv,
    Tangent,
    Color,
    Joints,
    Weights,
}

impl Attribute {
    pub const ALL: [Self; 7] = [
        Self::Position,
        Self::Normal,
        Self::Uv,
        Self::Tangent,
        Self::Color,
        Self::Joints,
        Self::Weights,
    ];

    pub const fn lanes(self) -> usize {
        match self {
            Self::Position | Self::Normal => 3,
            Self::Uv => 2,
            _ => 4,
        }
    }

    pub const fn stride(self) -> usize {
        self.lanes()
            * if matches!(self, Self::Joints) {
                size_of::<u16>()
            } else {
                size_of::<f32>()
            }
    }
}

#[derive(Clone, Debug)]
pub enum Indices {
    Short(Vec<u16>),
    Wide(Vec<u32>),
}

impl Indices {
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.len()).map(|i| match self {
            Self::Short(indices) => usize::from(indices[i]),
            Self::Wide(indices) => indices[i] as usize,
        })
    }

    pub fn to_vec(&self) -> Vec<u32> {
        match self {
            Self::Short(list) => list.iter().copied().map(u32::from).collect(),
            Self::Wide(list) => list.clone(),
        }
    }

    pub fn new(indices: Vec<u32>) -> Self {
        // The largest value of each index type is WebGL2's primitive restart.
        if indices.iter().all(|&index| index < u32::from(u16::MAX)) {
            Self::Short(indices.into_iter().map(|index| index as u16).collect())
        } else {
            Self::Wide(indices)
        }
    }

    pub fn bytes(&self) -> &[u8] {
        match self {
            Self::Short(list) => cast_slice(list),
            Self::Wide(list) => cast_slice(list),
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Self::Short(list) => list.len(),
            Self::Wide(list) => list.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn fits(&self, count: usize) -> bool {
        match self {
            Self::Short(list) => list
                .iter()
                .all(|&i| i != u16::MAX && usize::from(i) < count),
            Self::Wide(list) => list.iter().all(|&i| i != u32::MAX && (i as usize) < count),
        }
    }
}

#[derive(Clone, Default, Debug)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    pub tangents: Vec<[f32; 4]>,
    pub colors: Vec<[f32; 4]>,
    pub joints: Vec<[u16; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub indices: Option<Indices>,
}

impl Mesh {
    pub fn stream(&self, attribute: Attribute) -> &[u8] {
        match attribute {
            Attribute::Position => cast_slice(&self.positions),
            Attribute::Normal => cast_slice(&self.normals),
            Attribute::Uv => cast_slice(&self.uv),
            Attribute::Tangent => cast_slice(&self.tangents),
            Attribute::Color => cast_slice(&self.colors),
            Attribute::Joints => cast_slice(&self.joints),
            Attribute::Weights => cast_slice(&self.weights),
        }
    }

    pub fn draw_count(&self) -> usize {
        self.indices
            .as_ref()
            .map_or(self.positions.len(), Indices::len)
    }

    pub fn bytes(&self) -> usize {
        let vertices: usize = Attribute::ALL.iter().map(|&a| self.stream(a).len()).sum();
        vertices + self.indices.as_ref().map_or(0, |i| i.bytes().len())
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        let count = self.positions.len();
        if count == 0 || self.draw_count() == 0 || !self.draw_count().is_multiple_of(3) {
            return Err("expected complete triangles");
        }
        if self
            .indices
            .as_ref()
            .is_some_and(|indices| !indices.fits(count))
        {
            return Err("mesh index outside the vertex array");
        }
        for attr in Attribute::ALL {
            let bytes = self.stream(attr);
            if !bytes.is_empty() && bytes.len() != count * attr.stride() {
                return Err("vertex streams have different lengths");
            }
        }
        if self.joints.is_empty() != self.weights.is_empty() {
            return Err("each joint index requires a weight");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_meshes_and_large_stands_choose_lossless_indices() {
        let small = Indices::new(vec![0, 1, 65_534]);
        assert_eq!(small.bytes().len(), 6);
        assert_eq!(Indices::new(vec![0, 1, 65_535]).bytes().len(), 12);
        let big = Indices::new(vec![0, 65_535, 65_536]);
        assert_eq!(big.bytes().len(), 12);
        assert!(big.fits(65_537));
        assert!(!big.fits(65_536));
    }

    #[test]
    fn all_vertex_inputs_are_tightly_packed_and_per_vertex() {
        let mut mesh = Mesh {
            positions: vec![[1., 2., 3.]; 3],
            normals: vec![[0., 1., 0.]; 3],
            uv: vec![[0.; 2]; 3],
            tangents: vec![[1., 0., 0., 1.]; 3],
            colors: vec![[1.; 4]; 3],
            joints: vec![[0, 1, 2, 3]; 3],
            weights: vec![[0.25; 4]; 3],
            indices: Some(Indices::new(vec![2, 0, 1])),
        };
        assert_eq!(
            Attribute::ALL.map(Attribute::stride),
            [12, 12, 8, 16, 16, 8, 16]
        );
        assert_eq!(mesh.bytes(), 3 * 88 + 6);
        mesh.validate().unwrap();
        mesh.weights.clear();
        assert!(mesh.validate().is_err());
        mesh.joints.clear();
        mesh.indices = Some(Indices::new(vec![2, 3, 1]));
        assert!(mesh.validate().is_err());
        mesh.indices = None;
        mesh.validate().unwrap();
        mesh.normals.pop();
        assert!(mesh.validate().is_err());
    }
}
