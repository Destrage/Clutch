//! Clutch's own characters, made by `tools/avatars/build.py`.

use crate::{CharacterData, CharacterError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Cartoon,
    Realistic,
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

/// In the order they are offered.
pub const BUILT_IN: &[BuiltIn] = characters![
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
    "fox" "Fox" Cartoon,
    "cat" "Cat" Cartoon,
    "pumpkin" "Pumpkin" Cartoon,
    "toast" "Toast" Cartoon,
    "crusader" "Crusader" Realistic,
    "trooper" "Trooper" Realistic,
    "helmet" "Race driver" Realistic,
    "android" "Android" Realistic,
    "survivor" "Survivor" Realistic,
];
