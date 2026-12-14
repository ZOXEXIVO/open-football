use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Encoding {
    Srgb,
    Linear,
    Coverage,
}

impl Encoding {
    pub fn channels(self) -> usize {
        match self {
            Self::Srgb | Self::Linear => 4,
            Self::Coverage => 1,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Filter {
    Nearest,
    Linear,
    Trilinear,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Level {
    pub width: u32,
    pub height: u32,
    pub bytes: Range<usize>,
}

/// Mips are kept in the same contiguous order as the procedural builders
/// emit them. Coverage-preserving lettering levels survive upload intact.
#[derive(Debug)]
pub struct Texture {
    pub encoding: Encoding,
    pub repeat: [bool; 2],
    pub anisotropy: u16,
    pub filter: Filter,
    levels: Vec<Level>,
    data: Vec<u8>,
}

impl Texture {
    pub fn new(
        width: u32,
        height: u32,
        encoding: Encoding,
        data: Vec<u8>,
    ) -> Result<Self, &'static str> {
        if width == 0 || height == 0 {
            return Err("empty texture");
        }
        let mut levels = Vec::new();
        let (mut width, mut height, mut start) = (width, height, 0usize);
        loop {
            let end = (width as usize)
                .checked_mul(height as usize)
                .and_then(|pixels| pixels.checked_mul(encoding.channels()))
                .and_then(|bytes| start.checked_add(bytes))
                .ok_or("texture size overflow")?;
            if end > data.len() {
                return Err("truncated texture level");
            }
            levels.push(Level {
                width,
                height,
                bytes: start..end,
            });
            if end == data.len() {
                break;
            }
            if width == 1 && height == 1 {
                return Err("unexpected bytes after last texture level");
            }
            start = end;
            width = (width / 2).max(1);
            height = (height / 2).max(1);
        }
        let filter = if levels.len() > 1 {
            Filter::Trilinear
        } else {
            Filter::Linear
        };
        Ok(Self {
            encoding,
            repeat: [false; 2],
            anisotropy: 1,
            filter,
            levels,
            data,
        })
    }

    pub fn levels(&self) -> impl ExactSizeIterator<Item = (&Level, &[u8])> {
        self.levels
            .iter()
            .map(|level| (level, &self.data[level.bytes.clone()]))
    }

    pub fn bytes(&self) -> usize {
        self.data.len()
    }

    pub fn pixels(&mut self) -> &mut [u8] {
        &mut self.data
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_non_square_levels_keep_their_coverage_and_offsets() {
        let map = Texture::new(5, 2, Encoding::Coverage, (0..13).collect()).unwrap();
        assert_eq!(
            map.levels()
                .map(|(level, _)| (level.width, level.height))
                .collect::<Vec<_>>(),
            [(5, 2), (2, 1), (1, 1)]
        );
        assert_eq!(map.levels().nth(1).unwrap().1, [10, 11]);
        assert_eq!(map.bytes(), 13);
        assert_eq!(map.filter, Filter::Trilinear);
        for size in [0, 9, 11, 14] {
            assert!(Texture::new(5, 2, Encoding::Coverage, vec![0; size]).is_err());
        }
    }

    #[test]
    fn color_and_normal_maps_share_sizes_but_have_distinct_transfer_functions() {
        for encoding in [Encoding::Srgb, Encoding::Linear] {
            let map = Texture::new(8, 4, encoding, vec![0; 160]).unwrap();
            assert_eq!(map.levels().len(), 2);
            assert_eq!(map.encoding, encoding);
            assert_eq!(map.levels().nth(1).unwrap().1.len(), 32);
        }
        assert!(Texture::new(u32::MAX, u32::MAX, Encoding::Linear, Vec::new()).is_err());
    }
}
