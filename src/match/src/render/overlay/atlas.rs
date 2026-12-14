use crate::art::textures::Textures;
use crate::art::typeface::{Faces, Typeface};
use crate::render::Held;
use crate::render::asset::Allocation;
use glam::Vec2;
use std::collections::HashMap;
use std::rc::Rc;
use swash::FontRef;
use swash::scale::{Render, ScaleContext, Source};
use swash::shape::ShapeContext;
use swash::text::Script;
use swash::zeno::{Format, Vector};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Icon {
    Play,
    Pause,
    Up,
    Down,
    Goal,
    Chance,
    Change,
    Dip,
}
impl Icon {
    fn mask(self) -> (u32, Vec<u8>) {
        match self {
            Self::Play => Textures::play_icon_alpha(),
            Self::Pause => Textures::pause_icon_alpha(),
            Self::Up => Textures::lift_icon_alpha(true),
            Self::Down => Textures::lift_icon_alpha(false),
            Self::Goal => Textures::goal_icon_alpha(),
            Self::Chance => Textures::chance_icon_alpha(),
            Self::Change => Textures::substitution_icon_alpha(),
            Self::Dip => Textures::vignette_alpha(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Face {
    Outfit,
    Manrope,
}
impl Face {
    pub fn for_text(text: &str) -> Self {
        if text.chars().all(Faces::in_outfit) {
            Self::Outfit
        } else {
            Self::Manrope
        }
    }
    pub fn all<'a>(texts: impl IntoIterator<Item = &'a str>) -> Self {
        if texts.into_iter().all(|t| Self::for_text(t) == Self::Outfit) {
            Self::Outfit
        } else {
            Self::Manrope
        }
    }
}

pub(super) struct Glyph {
    pub id: u16,
    pub at: Vec2,
}
pub(super) struct Run {
    pub glyphs: Vec<Glyph>,
    pub width: f32,
    pub baseline: f32,
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
struct Key {
    face: Face,
    glyph: u16,
    size: u32,
    fraction: u8,
}

#[derive(Default, Clone, Copy)]
pub(super) struct Tile {
    pub page: usize,
    pub uv: [f32; 4],
    pub offset: Vec2,
    pub size: Vec2,
}

pub(super) struct Patch {
    pub page: usize,
    pub rect: [u32; 4],
    pub pixels: Vec<u8>,
    _charge: Allocation,
}

#[derive(Default)]
struct Shelf {
    x: u32,
    y: u32,
    bottom: u32,
    page: usize,
}
impl Shelf {
    // One transparent pixel on every edge keeps bilinear filtering inside
    // the mask, also when a rounded viewport changes the true pixel ratio.
    fn reserve(&mut self, w: u32, h: u32) -> (u32, u32) {
        if self.x + w + 2 > Atlas::SIDE {
            self.x = 0;
            self.y = self.bottom;
        }
        if self.y + h + 2 > Atlas::SIDE {
            self.page += 1;
            self.x = 0;
            self.y = 0;
            self.bottom = 0;
        }
        let pos = (self.x + 1, self.y + 1);
        self.x += w + 2;
        self.bottom = self.bottom.max(self.y + h + 2);
        pos
    }
}

pub(super) struct Atlas {
    fonts: [FontRef<'static>; 2],
    shaping: ShapeContext,
    scale: ScaleContext,
    runs: [HashMap<String, Rc<Run>>; 2],
    glyphs: HashMap<Key, Tile>,
    icons: HashMap<Icon, Tile>,
    shelf: Shelf,
    pub cleared: bool,
    pub pending: Vec<Patch>,
}
impl Default for Atlas {
    fn default() -> Self {
        Self {
            fonts: [Typeface::OUTFIT, Typeface::MANROPE]
                .map(|data| FontRef::from_index(data, 0).expect("embedded viewer font")),
            shaping: ShapeContext::new(),
            scale: ScaleContext::new(),
            runs: Default::default(),
            glyphs: HashMap::new(),
            icons: HashMap::new(),
            shelf: Shelf::default(),
            pending: Vec::new(),
            cleared: false,
        }
    }
}

impl Atlas {
    pub const SIDE: u32 = 1024;
    pub fn pages(&self) -> usize {
        self.shelf.page + 1
    }
    pub fn reset(&mut self) {
        self.cleared = true;
        self.pending.clear();
        self.glyphs.clear();
        self.icons.clear();
        self.shelf = Shelf::default();
    }
    pub fn run(&mut self, face: Face, text: &str) -> Rc<Run> {
        let runs = &mut self.runs[face as usize];
        if let Some(run) = runs.get(text) {
            return run.clone();
        }
        if runs.len() >= 512 {
            runs.clear();
        }
        let font = self.fonts[face as usize];
        let script = if text.chars().any(|c| matches!(c, '\u{0400}'..='\u{052f}')) {
            Script::Cyrillic
        } else {
            Script::Latin
        };
        let mut shaper = self.shaping.builder(font).size(1.).script(script).build();
        shaper.add_str(text);
        let metrics = shaper.metrics();
        let mut run = Run {
            width: 0.,
            glyphs: Vec::new(),
            baseline: 0.5 * (metrics.ascent - metrics.descent),
        };
        let fallback = font.charmap().map('?');
        shaper.shape_with(|cluster| {
            for glyph in cluster.glyphs {
                let id = if glyph.id == 0 { fallback } else { glyph.id };
                run.glyphs.push(Glyph {
                    id,
                    at: Vec2::new(run.width + glyph.x, -glyph.y),
                });
                run.width += if glyph.id == 0 {
                    font.glyph_metrics(&[]).scale(1.).advance_width(fallback)
                } else {
                    glyph.advance
                };
            }
        });
        let run = Rc::new(run);
        runs.insert(text.to_owned(), run.clone());
        run
    }
    pub fn icon(&mut self, icon: Icon) -> Tile {
        if let Some(tile) = self.icons.get(&icon) {
            return *tile;
        }
        let (size, alpha) = icon.mask();
        let tile = self.add(size, size, Vec2::ZERO, alpha);
        self.icons.insert(icon, tile);
        tile
    }
    pub fn glyph(&mut self, face: Face, glyph: u16, size: f32, fraction: u8) -> Tile {
        let size = size.clamp(1., 512.);
        let key = Key {
            face,
            glyph,
            size: size.to_bits(),
            fraction,
        };
        if let Some(tile) = self.glyphs.get(&key) {
            return *tile;
        }
        let mut scaler = self
            .scale
            .builder(self.fonts[face as usize])
            .size(size)
            .hint(true)
            .build();
        let mask = Render::new(&[Source::Outline])
            .format(Format::Alpha)
            .offset(Vector::new(fraction as f32 * 0.25, 0.))
            .render(&mut scaler, glyph);
        let tile = match mask {
            None => Tile::default(),
            Some(image) => {
                let p = image.placement;
                self.add(
                    p.width,
                    p.height,
                    Vec2::new(p.left as f32, -(p.top as f32)),
                    image.data,
                )
            }
        };
        self.glyphs.insert(key, tile);
        tile
    }
    fn add(&mut self, w: u32, h: u32, offset: Vec2, pixels: Vec<u8>) -> Tile {
        if w == 0 || h == 0 {
            return Tile::default();
        }
        let (x, y) = self.shelf.reserve(w, h);
        let page = self.shelf.page;
        let rect = [x, y, w, h];
        let charge = Allocation::new(Held::Sheets, pixels.len());
        self.pending.push(Patch {
            page,
            rect,
            pixels,
            _charge: charge,
        });
        Tile {
            page,
            uv: rect.map(|u| u as f32 / Self::SIDE as f32),
            offset,
            size: Vec2::new(w as f32, h as f32),
        }
    }
}
