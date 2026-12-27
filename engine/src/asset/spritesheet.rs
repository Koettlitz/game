use std::borrow::Cow;

use bevy::prelude::*;
use bevy_elf::{AssetPathSpecProvider, FromDef, ResolveStrategy};
use serde::{Deserialize, Serialize};

#[derive(FromDef, Clone)]
#[elf(def_type(()))]
pub struct Spritesheet {
    #[elf(implicit, with_spec(
        sub_path = "images",
        resolve_strategy = ResolveStrategy::FileStemIsId { extension: "png" }
    ))]
    pub image: Handle<Image>,

    #[elf(implicit, with_spec(
        sub_path = "layouts",
        resolve_strategy = ResolveStrategy::FileStemIsId { extension: "tl.ron" }
    ))]
    pub layout: Handle<TextureAtlasLayout>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum SpritesheetKind {
    Tile,
    Object,
}

impl AssetPathSpecProvider for SpritesheetKind {
    fn base_path(&self) -> Cow<'static, str> {
        match self {
            Self::Tile => Cow::Borrowed("tiles/spritesheets"),
            Self::Object => Cow::Borrowed("objects/spritesheets"),
        }
    }

    fn resolve_strategy(&self) -> ResolveStrategy {
        ResolveStrategy::FileStemIsId { extension: "png" }
    }
}

/// World space area of an atlas sprite (centered, no custom anchor).
/// `None` if the sprite has no atlas or its layout isn't loaded.
pub fn atlas_sprite_rect(
    sprite: &Sprite,
    transform: &GlobalTransform,
    layouts: &Assets<TextureAtlasLayout>,
) -> Option<Rect> {
    let atlas = sprite.texture_atlas.as_ref()?;
    let size = layouts
        .get(&atlas.layout)?
        .textures
        .get(atlas.index)?
        .size()
        .as_vec2();
    let (scale, _, translation) = transform.to_scale_rotation_translation();
    Some(Rect::from_center_size(
        translation.truncate(),
        size * scale.truncate(),
    ))
}

/// The topmost of `sprites` (by z) whose area contains `world_position`,
/// with its owner and that area.
pub fn topmost_sprite_at<'a>(
    sprites: impl IntoIterator<Item = (Entity, &'a Sprite, &'a GlobalTransform)>,
    world_position: Vec2,
    layouts: &Assets<TextureAtlasLayout>,
) -> Option<(Entity, Rect)> {
    sprites
        .into_iter()
        .filter_map(|(owner, sprite, transform)| {
            let rect = atlas_sprite_rect(sprite, transform, layouts)?;
            rect.contains(world_position)
                .then(|| (owner, transform.translation().z, rect))
        })
        .max_by(|(_, a, _), (_, b, _)| a.total_cmp(b))
        .map(|(owner, _, rect)| (owner, rect))
}
