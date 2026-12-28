//! The scene, labels, cut veil and captions are composited on one canvas.
//! Bounds are in logical pixels, with the origin at top left.
mod atlas;
mod quads;

use atlas::{Atlas, Tile};
pub use atlas::{Face, Icon};
use glam::Vec2;
pub use quads::Quads;

pub type Ink = [f32; 4];

#[derive(Default, Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Bounds {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn centered(at: Vec2, w: f32, h: f32) -> Self {
        Self::new(at.x - w * 0.5, at.y - h * 0.5, w, h)
    }
    pub fn center(self) -> Vec2 {
        Vec2::new(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
    pub fn contains(self, point: Vec2) -> bool {
        point.x >= self.x
            && point.x < self.x + self.w
            && point.y >= self.y
            && point.y < self.y + self.h
    }
    pub fn inset(self, amount: f32) -> Self {
        Self::new(
            self.x + amount,
            self.y + amount,
            self.w - amount * 2.,
            self.h - amount * 2.,
        )
    }
}

#[derive(Clone, Copy, Default)]
pub enum Align {
    Left,
    #[default]
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub struct Text {
    pub size: f32,
    pub ink: Ink,
    pub face: Option<Face>,
    pub align: Align,
}
impl Text {
    pub const fn new(size: f32, ink: Ink) -> Self {
        Self {
            size,
            ink,
            face: None,
            align: Align::Center,
        }
    }
    pub fn face(self, face: Face) -> Self {
        Self {
            face: Some(face),
            ..self
        }
    }
    pub fn align(self, align: Align) -> Self {
        Self { align, ..self }
    }
}

type Instance = [[f32; 4]; 4];
#[derive(Default)]
pub struct Overlay {
    atlas: Atlas,
    instances: Vec<Instance>,
    batches: Vec<(usize, usize)>,
    pub size: Vec2,
    scale: Vec2,
}
impl Overlay {
    pub fn begin(&mut self, logical: Vec2, width: u32, height: u32) {
        self.size = logical.max(Vec2::ONE);
        let scale = Vec2::new(width.max(1) as f32, height.max(1) as f32) / self.size;
        if (self.scale.y - scale.y).abs() > 0.01 || self.atlas.pages() > 2 {
            self.atlas.reset();
        }
        self.scale = scale;
        self.instances.clear();
        self.batches.clear();
    }
    #[cfg(test)]
    pub(crate) fn boxes(&self) -> impl Iterator<Item = Bounds> + '_ {
        self.instances.iter().map(|instance| {
            let [x, y, w, h] = instance[0];
            Bounds::new(x, y, w, h)
        })
    }
    /// Fade one group of labels, icons and plates together.
    pub fn layer(&mut self, opacity: f32, draw: impl FnOnce(&mut Self)) {
        if opacity <= 0. {
            return;
        }
        let start = self.instances.len();
        draw(self);
        if opacity < 1. {
            for [_, _, ink, _] in &mut self.instances[start..] {
                ink[3] *= opacity;
            }
        }
    }

    pub fn pending(&self) -> usize {
        self.atlas.pending.len()
    }
    pub fn width(&mut self, label: &str, text: Text) -> f32 {
        let face = text.face.unwrap_or_else(|| Face::for_text(label));
        self.atlas.run(face, label).width * text.size
    }
    /// Keep a full name legible when its column is narrower than the run.
    pub fn fit(&mut self, area: Bounds, label: &str, mut text: Text) {
        if area.w <= 0. || label.is_empty() {
            return;
        }
        let width = self.width(label, text);
        if width > area.w {
            text.size *= area.w / width;
        }
        self.label(area, label, text);
    }
    pub fn label(&mut self, bounds: Bounds, label: &str, text: Text) {
        if label.is_empty() || text.ink[3] <= 0. || text.size <= 0. {
            return;
        }
        let face = text.face.unwrap_or_else(|| Face::for_text(label));
        let run = self.atlas.run(face, label);
        let spare = bounds.w - run.width * text.size;
        let x = bounds.x
            + match text.align {
                Align::Left => 0.,
                Align::Center => spare * 0.5,
                Align::Right => spare,
            };
        let origin = Vec2::new(x, bounds.center().y + run.baseline * text.size);
        let size = (text.size * self.scale.y * 64.).round() / 64.;
        for glyph in &run.glyphs {
            let at = (origin + glyph.at * text.size) * self.scale;
            let x = (at.x * 4.).round() * 0.25;
            let tile = self
                .atlas
                .glyph(face, glyph.id, size, ((x - x.floor()) * 4.) as u8);
            let xy = (Vec2::new(x.floor(), at.y.round()) + tile.offset) / self.scale;
            let wh = tile.size / self.scale;
            self.quad(Bounds::new(xy.x, xy.y, wh.x, wh.y), tile, text.ink, 0., 0.);
        }
    }
    pub fn icon(&mut self, bounds: Bounds, icon: Icon, ink: Ink) {
        let tile = self.atlas.icon(icon);
        self.quad(bounds, tile, ink, 0., 0.);
    }
    pub fn rect(&mut self, bounds: Bounds, ink: Ink, radius: f32) {
        self.quad(bounds, Tile::default(), ink, radius, 0.);
    }
    pub fn stroke(&mut self, bounds: Bounds, ink: Ink, radius: f32, width: f32) {
        self.quad(bounds, Tile::default(), ink, radius, width);
    }
    fn quad(&mut self, b: Bounds, tile: Tile, ink: Ink, radius: f32, stroke: f32) {
        if ink[3] <= 0.
            || b.w <= 0.
            || b.h <= 0.
            || b.x >= self.size.x
            || b.y >= self.size.y
            || b.x + b.w < 0.
            || b.y + b.h < 0.
        {
            return;
        }
        let shape = [radius.min(b.w.min(b.h) * 0.5), stroke, 0., 0.];
        if self
            .batches
            .last()
            .is_none_or(|(page, _)| *page != tile.page)
        {
            self.batches.push((tile.page, self.instances.len()));
        }
        self.instances
            .push([[b.x, b.y, b.w, b.h], tile.uv, ink, shape]);
    }
}
