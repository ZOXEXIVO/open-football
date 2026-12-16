//! Uploaded club strips and shared player palettes. The slot keeps its own
//! name, number and face, so replacing a portrait cannot recolor a teammate.
use super::HairStyle;
use super::{
    Complexion, Fabric, Outfit, Palette, PlayerInfo, Profile, Strip, Textures, ViewerConfig,
    Wardrobe,
};
use crate::art::textures::Portrait;
use crate::players::body::Grain;
use crate::render::Held;
use crate::render::asset::Handle;
use crate::render::batch::Appearance;
use crate::render::color::Color;
use crate::render::material::{Alpha, Material};
use crate::render::surface::Surface;
use crate::render::texture::Texture;
use crate::render::upload::Map;
use std::collections::HashMap;
use wasm_bindgen::JsValue;

pub struct Uniforms {
    strips: [Strip; 4],
    kits: Vec<Appearance>,
    limbs: HashMap<(usize, usize), Appearance>,
    roughness: Handle<Map>,
    skin: Vec<Appearance>,
    hair: Vec<Appearance>,
    boots: Vec<Appearance>,
    gloves: Appearance,
}

impl Uniforms {
    pub fn new(surface: &Surface, config: &ViewerConfig) -> Result<Self, JsValue> {
        let strips = [
            Strip::outfield(&config.home, Wardrobe::HOME_FALLBACK),
            Strip::outfield(&config.away, Wardrobe::AWAY_FALLBACK),
            Strip::keeper(Wardrobe::KEEPERS[0]),
            Strip::keeper(Wardrobe::KEEPERS[1]),
        ];
        let roughness = Map::upload(surface, Held::Sheets, Fabric::sheet(None))?;
        let neutral = Complexion::tone(Palette::SKIN[Palette::SKIN.len() / 2]);
        let kits = strips
            .iter()
            .map(|strip| Self::cloth(surface, strip, neutral, &roughness, 0.18))
            .collect::<Result<_, _>>()?;
        let strands = Map::upload(surface, Held::Sheets, Textures::hair_map())?;
        let panel = Map::upload(surface, Held::Sheets, Fabric::boot())?;
        let hair = Palette::HAIR
            .iter()
            .map(|hex| Self::finish(Complexion::tone(hex), Some(strands.clone()), 0.84, 0.18))
            .collect();
        let skin = Palette::SKIN
            .iter()
            .map(|hex| Self::finish(Complexion::tone(hex), None, 0.62, 0.35))
            .collect();
        let boots = Complexion::BOOTS
            .iter()
            .map(|color| Self::finish(*color, Some(panel.clone()), 0.46, 0.35))
            .collect();
        let gloves = Self::finish(Wardrobe::GLOVES, None, 0.7, 0.5);
        Ok(Self {
            strips,
            kits,
            roughness,
            skin,
            hair,
            boots,
            gloves,
            limbs: HashMap::new(),
        })
    }

    fn finish(
        color: Color,
        albedo: Option<Handle<Map>>,
        roughness: f32,
        reflectance: f32,
    ) -> Appearance {
        Handle::new(Material {
            color: color.to_linear().to_f32_array(),
            albedo,
            roughness,
            reflectance,
            ..Material::default()
        })
    }

    fn cloth(
        surface: &Surface,
        strip: &Strip,
        skin: Color,
        roughness: &Handle<Map>,
        reflectance: f32,
    ) -> Result<Appearance, JsValue> {
        let pixels = Fabric::sheet(Some([
            skin,
            strip.shirt,
            strip.trim,
            strip.shorts,
            strip.socks,
        ]));
        Ok(Handle::new(Material {
            albedo: Some(Map::upload(surface, Held::Sheets, pixels)?),
            fabric: Some(roughness.clone()),
            roughness: 1.,
            reflectance,
            ..Material::default()
        }))
    }

    fn limb(
        &mut self,
        surface: &Surface,
        strip: usize,
        tone: usize,
    ) -> Result<Appearance, JsValue> {
        let key = (strip, tone);
        if let Some(material) = self.limbs.get(&key) {
            return Ok(material.clone());
        }
        let skin = Complexion::tone(Palette::SKIN[tone]);
        let appearance = Self::cloth(surface, &self.strips[strip], skin, &self.roughness, 0.35)?;
        self.limbs.insert(key, appearance.clone());
        Ok(appearance)
    }

    fn printed(surface: &Surface, ink: Color, texture: Texture) -> Result<Appearance, JsValue> {
        let mut color = ink.to_linear().to_f32_array();
        color[3] = 1.;
        Ok(Handle::new(Material {
            color,
            albedo: Some(Map::upload(surface, Held::Faces, texture)?),
            alpha: Alpha::Coverage,
            roughness: 0.85,
            ..Material::default()
        }))
    }

    pub(crate) fn photo(
        player: &PlayerInfo,
        picture: &Portrait,
        grain: Grain,
    ) -> (Texture, Option<usize>) {
        let mut look = Complexion::face(player);
        look.shaved = true;
        if let Some(tone) = picture.hair_tone() {
            look.hair = Color::srgb(tone.x, tone.y, tone.z);
        }
        let skin = picture.cheek_tone();
        if let Some(tone) = skin {
            look.skin = Color::srgb(tone.x, tone.y, tone.z);
        }
        let layout = Complexion::layout(player.id);
        let sheet = Textures::face_sheet(&layout, &look, Some(picture), grain);
        (sheet, skin.map(Complexion::nearest_skin))
    }

    /// Build the complete replacement before releasing the painted face.
    pub(crate) fn replace(
        &mut self,
        surface: &Surface,
        player: &PlayerInfo,
        outfit: &mut Outfit<Appearance>,
        picture: &Portrait,
        grain: Grain,
    ) -> Result<(), JsValue> {
        let (sheet, skin) = Self::photo(player, picture, grain);
        let map = Map::upload(surface, Held::Faces, sheet)?;
        if let Some(entry) = skin {
            outfit.limb = self.limb(surface, outfit.strip, entry)?;
            outfit.skin = self.skin[entry].clone();
            if !player.is_goalkeeper() {
                outfit.hands = outfit.skin.clone();
            }
        }
        outfit.face = Self::finish(Color::WHITE, Some(map), 0.62, 0.35);
        outfit.hair_style = HairStyle::Shaved;
        Ok(())
    }

    pub fn outfit(
        &mut self,
        surface: &Surface,
        player: &PlayerInfo,
    ) -> Result<Outfit<Appearance>, JsValue> {
        let strip = Wardrobe::strip_index(player);
        let tone = Complexion::skin(player);
        let skin = self.skin[tone].clone();
        let ink = self.strips[strip].print;
        let cloth = self.strips[strip].shirt;
        let name = Textures::name_map(&player.last_name)
            .map(|t| Self::printed(surface, ink, t))
            .transpose()?;
        let name_front = Textures::name_plate_map(&player.last_name, ink, cloth)
            .map(|t| Self::printed(surface, Color::WHITE, t))
            .transpose()?;
        let number = (player.shirt_number > 0)
            .then(|| Self::printed(surface, ink, Textures::number_map(player.shirt_number)))
            .transpose()?;
        let face = Textures::face_sheet(
            &Complexion::layout(player.id),
            &Complexion::face(player),
            None,
            Grain::FULL,
        );
        let face = Self::finish(
            Color::WHITE,
            Some(Map::upload(surface, Held::Faces, face)?),
            0.62,
            0.35,
        );
        Ok(Outfit {
            profile: Profile::of(player.id),
            kit: self.kits[strip].clone(),
            limb: self.limb(surface, strip, tone)?,
            strip,
            boots: self.boots[Complexion::boots(player.id)].clone(),
            hands: if player.is_goalkeeper() {
                self.gloves.clone()
            } else {
                skin.clone()
            },
            skin,
            face,
            hair: self.hair[Complexion::hair(player)].clone(),
            hair_style: Complexion::hair_style(player.id),
            number,
            name,
            name_front,
        })
    }
}
