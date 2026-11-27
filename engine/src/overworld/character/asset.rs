use crate::overworld::character::Orientation;
use crate::{animation::SpriteAnimationAsset, asset::AssetsExt};
use bevy::prelude::*;
use bevy_elf::{AssetRef, FromDef, ResolveStrategy, asset_spec};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Asset, TypePath, FromDef)]
#[asset_spec(
    base_path = "game://characters",
    resolve_strategy = ResolveStrategy::FileStemIsId { extension: "char.ron" }
)]
pub struct CharacterAsset {
    pub animations: HashMap<CharacterState, CharacterVisual>,

    pub spritesheet: CharacterSpritesheet,

    pub position: Vec3,
    pub orientation: Orientation,
    pub behaviour: Option<CharacterBehaviour>,
    pub dialog: Option<String>,
}

#[derive(FromDef, Clone, Debug)]
pub struct CharacterSpritesheet {
    #[elf(with_spec(base_path = "characters/images"))]
    pub image: AssetRef<Image>,

    #[elf(with_spec(
        base_path = "characters/layouts",
        resolve_strategy = ResolveStrategy::FileStemIsId { extension: "tl.ron" }
    ))]
    pub layout: AssetRef<TextureAtlasLayout>,
}

impl CharacterSpritesheet {
    pub fn image(&self) -> &AssetRef<Image> {
        &self.image
    }

    pub fn layout(&self) -> &AssetRef<TextureAtlasLayout> {
        &self.layout
    }

    pub fn into_def(self) -> <Self as FromDef>::Def {
        CharacterSpritesheetDef {
            image: self.image.id().to_owned(),
            layout: self.layout.id().to_owned(),
        }
    }
}

#[derive(FromDef, Clone)]
pub enum CharacterBehaviour {
    Walking(Route),
}

#[derive(FromDef, Clone, Serialize, Deserialize, Debug)]
#[elf(def_type(Self))]
pub struct Route {
    pub targets: Vec<UVec2>,
    pub cycle: bool,
}

#[derive(FromDef, Debug, Clone)]
pub enum CharacterVisual {
    Static(usize),
    Animated(
        #[elf(with_spec(
            base_path = "characters/animations",
            resolve_strategy = ResolveStrategy::FileStemIsId { extension: "ani.ron" }
        ))]
        AssetRef<SpriteAnimationAsset>,
    ),
}

impl CharacterVisual {
    pub fn atlas_index(&self, animations: &Assets<SpriteAnimationAsset>) -> Result<usize> {
        Ok(match self {
            Self::Static(idx) => *idx,
            Self::Animated(animation) => animations.require_handle(animation.handle())?.frames[0],
        })
    }

    pub fn into_def(self) -> <Self as FromDef>::Def {
        match self {
            Self::Static(idx) => CharacterVisualDef::Static(idx),
            Self::Animated(asset_ref) => CharacterVisualDef::Animated(asset_ref.id().to_owned()),
        }
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq, Deserialize, Serialize, Debug)]
pub enum CharacterState {
    Standing(Orientation),
    Walking(Orientation),
}

impl Default for CharacterState {
    fn default() -> Self {
        Self::Standing(Orientation::default())
    }
}

impl From<(super::CharacterState, Orientation)> for CharacterState {
    fn from((state, orientation): (super::CharacterState, Orientation)) -> Self {
        match state {
            super::CharacterState::Standing => Self::Standing(orientation),
            super::CharacterState::Walking => Self::Walking(orientation),
        }
    }
}

impl From<CharacterState> for super::CharacterState {
    fn from(value: CharacterState) -> Self {
        match value {
            CharacterState::Standing(_) => Self::Standing,
            CharacterState::Walking(_) => Self::Walking,
        }
    }
}

impl From<CharacterState> for (super::CharacterState, super::Orientation) {
    fn from(value: CharacterState) -> Self {
        match value {
            CharacterState::Standing(orientation) => (super::CharacterState::Standing, orientation),
            CharacterState::Walking(orientation) => (super::CharacterState::Walking, orientation),
        }
    }
}
