//! Characters put together from built-in parts. Every part fits every other: heads are closed and
//! have their front at the same place (`tools/avatars/build.py`).

use crate::{CharacterData, CharacterError};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Head,
    Eyes,
    Mouth,
    Hat,
    Extra,
}

impl Slot {
    pub const ALL: [Self; 5] = [Self::Head, Self::Eyes, Self::Mouth, Self::Hat, Self::Extra];

    /// The parts to choose from.
    pub fn choices(self) -> impl Iterator<Item = &'static Choice> {
        CHOICES.iter().filter(move |c| c.slot == self)
    }

    /// Hats and extras can be left out.
    pub fn optional(self) -> bool {
        matches!(self, Self::Hat | Self::Extra)
    }
}

/// A part to choose.
#[derive(Clone, Copy, Debug)]
pub struct Choice {
    pub slot: Slot,
    /// Saved in characters: never change or reuse one.
    pub id: &'static str,
    pub name: &'static str,
    glb: &'static [u8],
}

impl Choice {
    /// The color it has by itself (sRGB), if it can take another one.
    pub fn color(&self) -> Option<[u8; 3]> {
        if self.slot == Slot::Mouth {
            return None;
        }
        let parts = CharacterData::from_glb(self.glb).ok()?.parts;
        let main = parts.iter().find(|p| p.main)?;
        let display = |c: f32| {
            let c = if c <= 0.003_130_8 {
                c * 12.92
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            };
            (c * 255.0).round() as u8
        };
        Some(main.material.color.map(display))
    }
}

macro_rules! choices {
    ($($slot:ident $id:literal $name:literal,)*) => {
        &[$(Choice {
            slot: Slot::$slot,
            id: $id,
            name: $name,
            glb: include_bytes!(concat!("../parts/", $id, ".glb")),
        }),*]
    };
}

const CHOICES: &[Choice] = choices![
    Head "head_round" "Round",
    Head "head_long" "Long",
    Head "head_wide" "Wide",
    Head "head_square" "Square",
    Head "head_metal" "Metal",
    Head "head_furry" "Furry",
    Eyes "eyes_big" "Big",
    Eyes "eyes_small" "Small",
    Eyes "eyes_sleepy" "Sleepy",
    Eyes "eyes_angry" "Angry",
    Eyes "eyes_glow" "Glowing",
    Eyes "eyes_one" "One eye",
    Mouth "mouth_simple" "Simple",
    Mouth "mouth_grin" "Grin",
    Mouth "mouth_small" "Small",
    Mouth "mouth_fangs" "Fangs",
    Mouth "mouth_robot" "Robot",
    Mouth "mouth_beak" "Beak",
    Hat "hat_cap" "Cap",
    Hat "hat_propeller" "Propeller hat",
    Hat "hat_top" "Top hat",
    Hat "hat_party" "Party hat",
    Hat "hat_crown" "Crown",
    Hat "hat_headphones" "Headphones",
    Hat "hat_ears" "Cat ears",
    Hat "hat_horns" "Horns",
    Hat "hat_mohawk" "Mohawk",
    Extra "extra_glasses" "Glasses",
    Extra "extra_shades" "Sunglasses",
    Extra "extra_moustache" "Moustache",
    Extra "extra_beard" "Beard",
    Extra "extra_clown" "Clown nose",
    Extra "extra_patch" "Eye patch",
    Extra "extra_blush" "Rosy cheeks",
    Extra "extra_bandana" "Bandana",
];

/// Hats that lie close on the head, and how much taller the long head is above `BROW`.
const FITTED: [&str; 2] = ["hat_headphones", "hat_mohawk"];
const BROW: f32 = 0.6;
const LONG: f32 = 1.44;

/// One chosen part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pick {
    /// [`Choice::id`], or empty for none.
    pub part: String,
    /// sRGB, instead of the part's own color.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<[u8; 3]>,
}

impl Pick {
    fn of(part: &str) -> Self {
        Self {
            part: part.into(),
            color: None,
        }
    }
}

/// A character made by the user.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recipe {
    pub head: Pick,
    pub eyes: Pick,
    pub mouth: Pick,
    pub hat: Pick,
    pub extra: Pick,
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            head: Pick::of("head_round"),
            eyes: Pick::of("eyes_big"),
            mouth: Pick::of("mouth_simple"),
            hat: Pick::of("hat_propeller"),
            extra: Pick::default(),
        }
    }
}

impl Recipe {
    pub fn pick(&self, slot: Slot) -> &Pick {
        match slot {
            Slot::Head => &self.head,
            Slot::Eyes => &self.eyes,
            Slot::Mouth => &self.mouth,
            Slot::Hat => &self.hat,
            Slot::Extra => &self.extra,
        }
    }

    pub fn pick_mut(&mut self, slot: Slot) -> &mut Pick {
        match slot {
            Slot::Head => &mut self.head,
            Slot::Eyes => &mut self.eyes,
            Slot::Mouth => &mut self.mouth,
            Slot::Hat => &mut self.hat,
            Slot::Extra => &mut self.extra,
        }
    }

    /// The part in use. One this version doesn't have (from a newer one) becomes the first, or
    /// none where that is possible.
    pub fn choice(&self, slot: Slot) -> Option<&'static Choice> {
        let id = &self.pick(slot).part;
        let found = slot.choices().find(|c| c.id == *id);
        found.or_else(|| slot.choices().next().filter(|_| !slot.optional()))
    }

    pub fn build(&self) -> Result<CharacterData, CharacterError> {
        let mut parts = Vec::new();
        for slot in Slot::ALL {
            let Some(choice) = self.choice(slot) else {
                continue;
            };
            // It is behind the bandana.
            if slot == Slot::Mouth && self.extra.part == "extra_bandana" {
                continue;
            }
            let color = self.pick(slot).color;
            for mut part in CharacterData::from_glb(choice.glb)?.parts {
                if let (true, Some(c)) = (part.main, color) {
                    let c = c.map(|c| crate::import::srgb(f32::from(c) / 255.0));
                    let glows = part.material.glow.iter().sum::<f32>() > 0.0;
                    if glows {
                        part.material.glow = c.map(|c| c * 1.8);
                    }
                    part.material.color = c;
                }
                if FITTED.contains(&choice.id) && self.head.part == "head_long" {
                    for v in &mut part.mesh.vertices {
                        v.position[1] += (v.position[1] - BROW).max(0.0) * (LONG - 1.0);
                    }
                }
                // The camera's own color setting changes the head.
                part.main &= slot == Slot::Head;
                parts.push(part);
            }
        }
        Ok(CharacterData {
            parts,
            pictures: Vec::new(),
            moves: Vec::new(),
            imported: None,
        })
    }
}
