//! Clutch's own characters, made by `tools/avatars/build.py` and `anime.py`.

use crate::{CharacterData, CharacterError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Cartoon,
    Realistic,
    Anime,
}

/// A character that comes with Clutch.
#[derive(Clone, Copy, Debug)]
pub struct BuiltIn {
    /// Saved in projects: never change or reuse one.
    pub id: &'static str,
    pub name: &'static str,
    pub style: Style,
    glb: &'static [u8],
}

impl BuiltIn {
    pub fn find(id: &str) -> Option<&'static BuiltIn> {
        BUILT_IN.iter().find(|c| c.id == id)
    }

    pub fn load(&self) -> Result<CharacterData, CharacterError> {
        CharacterData::from_glb(self.glb)
    }
}

macro_rules! characters {
    ($($id:literal $name:literal $style:ident,)*) => {
        &[$(BuiltIn {
            id: $id,
            name: $name,
            style: Style::$style,
            glb: include_bytes!(concat!("../characters/", $id, ".glb")),
        }),*]
    };
}

/// In the order they are offered. The realistic and anime ones come first: at the end of a long list nobody
/// finds them.
pub const BUILT_IN: &[BuiltIn] = characters![
    "crusader" "Crusader" Realistic,
    "trooper" "Trooper" Realistic,
    "helmet" "Race driver" Realistic,
    "survivor" "Survivor" Realistic,
    "anime_girl" "Twin tails" Anime,
    "anime_boy" "Headset boy" Anime,
    "anime_cat" "Cat girl" Anime,
    "anime_dragon" "Dragon girl" Anime,
    "knight" "Knight" Cartoon,
    "soldier" "Space soldier" Cartoon,
    "ninja" "Ninja" Cartoon,
    "zombie" "Zombie" Cartoon,
    "racer" "Racer" Cartoon,
    "robot" "Robot" Cartoon,
    "alien" "Alien" Cartoon,
    "block" "Block head" Cartoon,
    "pirate" "Pirate" Cartoon,
    "wizard" "Wizard" Cartoon,
    "santa" "Santa" Cartoon,
    "cat" "Cat" Cartoon,
    "pumpkin" "Pumpkin" Cartoon,
    "toast" "Toast" Cartoon,
];
