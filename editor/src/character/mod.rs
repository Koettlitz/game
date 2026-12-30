use std::collections::HashSet;

use bevy::{
    ecs::system::{SystemParam, SystemState},
    prelude::*,
};
use bevy_elf::{AppExt, AssetRef};
use bevy_entity_lookup::EntityId;
use engine::{
    animation::{Animated, SpriteAnimationAsset},
    asset::{AssetSetPlugin, AssetsExt, spritesheet::topmost_sprite_at},
    overworld::{
        CHARACTER_LAYER,
        character::{
            CHARACTER_SPRITE_SCALE, Orientation,
            asset::{CharacterState, CharacterVisual},
        },
        lozo::{InLozo, LozoCommands},
        tile::GridSize,
    },
};

use asset::CharacterKindAsset;

use crate::{
    edit::Edit,
    ui::{GridShrunk, SpawnCursorSprite},
};

pub mod asset;
pub mod io;

pub struct CharacterPlugin;

impl Plugin for CharacterPlugin {
    fn build(&self, app: &mut App) {
        app.init_ron_asset::<CharacterKindAsset>()
            .add_plugins((
                AssetSetPlugin::<CharacterKindAsset>::default(),
                io::export::ExportPlugin,
                io::save::CharacterSavePlugin,
                io::load::CharacterLoadPlugin,
            ))
            .add_observer(spawn_cursor_sprite)
            .add_observer(remove_characters_outside_grid);
    }
}

fn spawn_cursor_sprite(
    event: On<SpawnCursorSprite<CharacterKindAsset>>,
    character_kinds: Res<Assets<CharacterKindAsset>>,
    animations: Res<Assets<SpriteAnimationAsset>>,
    mut commands: Commands,
) -> Result {
    let asset = character_kinds.require_handle(&event.asset)?;

    let mut sprite = Sprite::from_atlas_image(
        asset.spritesheet.image().handle().clone(),
        TextureAtlas {
            layout: asset.spritesheet.layout().handle().clone(),
            index: asset.default_visual().atlas_index(&animations)?,
        },
    );
    sprite.color = sprite.color.with_alpha(event.alpha);

    commands
        .entity(event.parent)
        .with_child((sprite, Transform::from_scale(CHARACTER_SPRITE_SCALE)));

    Ok(())
}

#[derive(Component)]
#[require(Transform, Sprite)]
pub struct Character {
    pub asset_ref: AssetRef<CharacterKindAsset>,
    pub orientation: Orientation,
}

/// Despawns every character of the shrunk lozo that stands outside the grid.
fn remove_characters_outside_grid(
    event: On<GridShrunk>,
    grid_size: Query<&GridSize>,
    characters: Query<(Entity, &Transform, &InLozo), With<Character>>,
    mut commands: Commands,
) -> Result {
    let grid_size = grid_size.get(event.lozo_entity)?;

    for (entity, transform, in_lozo) in &characters {
        if in_lozo.entity() == event.lozo_entity && !grid_size.contains(transform) {
            commands.entity(entity).despawn();
        }
    }

    Ok(())
}

pub struct SpawnCharacter {
    pub lozo_entity: Entity,
    pub world_position: Vec2,
    pub character_kind: AssetRef<CharacterKindAsset>,
    pub orientation: Orientation,
}

impl Edit for SpawnCharacter {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Option<Box<dyn Edit>>> {
        let mut system_state = SystemState::<CharacterSpawner>::new(world);
        let mut character_spawner = system_state.get_mut(world)?;

        character_spawner.spawn_character(
            self.lozo_entity,
            self.world_position,
            self.character_kind,
            self.orientation,
        )?;

        Ok(Some(Box::new(DespawnCharacter {
            lozo: self.lozo_entity,
            world_position: self.world_position,
            removed: HashSet::new(),
        })))
    }
}

#[derive(SystemParam)]
pub struct CharacterSpawner<'w, 's> {
    assets: Res<'w, Assets<CharacterKindAsset>>,
    commands: LozoCommands<'w, 's>,
}

impl<'w, 's> CharacterSpawner<'w, 's> {
    pub fn spawn_character(
        &mut self,
        lozo_entity: Entity,
        world_position: Vec2,
        character_kind: AssetRef<CharacterKindAsset>,
        orientation: Orientation,
    ) -> Result {
        let asset = self.assets.require_handle(character_kind.handle())?;
        let (index, animation) = match &asset.animations[&CharacterState::Standing(orientation)] {
            CharacterVisual::Static(idx) => (*idx, None),
            CharacterVisual::Animated(animation) => (0, Some(animation)),
        };

        let mut sprite_commands = self.commands.spawn_into_lozo(
            lozo_entity,
            (
                Character {
                    asset_ref: character_kind.clone(),
                    orientation,
                },
                Sprite::from_atlas_image(
                    asset.spritesheet.image().handle().clone(),
                    TextureAtlas {
                        layout: asset.spritesheet.layout().handle().clone(),
                        index,
                    },
                ),
                Transform::from_translation(world_position.extend(CHARACTER_LAYER))
                    .with_scale(CHARACTER_SPRITE_SCALE),
            ),
        )?;
        sprite_commands.insert(EntityId::new(format!("character{}", sprite_commands.id())));
        if let Some(animation) = animation {
            sprite_commands.insert(Animated::by(animation.handle().clone()));
        }

        Ok(())
    }
}

pub struct DespawnCharacter {
    pub lozo: Entity,
    pub world_position: Vec2,
    pub removed: HashSet<Entity>,
}

impl Edit for DespawnCharacter {
    fn apply(mut self: Box<Self>, world: &mut World) -> Result<Option<Box<dyn Edit>>> {
        let mut system_state = SystemState::<CharacterDespawner>::new(world);
        let mut character_despawner = system_state.get_mut(world)?;

        let Some(entity) =
            character_despawner.despawn_character_at(self.lozo, self.world_position, &self.removed)
        else {
            return Ok(None);
        };
        self.removed.insert(entity);
        let character = world
            .get::<Character>(entity)
            .ok_or_else(|| "Character returned by the character_despawner not found")?;

        Ok(Some(Box::new(SpawnCharacter {
            lozo_entity: self.lozo,
            world_position: self.world_position,
            character_kind: character.asset_ref.clone(),
            orientation: character.orientation,
        })))
    }
}

/// Removes characters by their sprite's area.
#[derive(SystemParam)]
pub struct CharacterDespawner<'w, 's> {
    characters: Query<
        'w,
        's,
        (
            Entity,
            &'static Sprite,
            &'static GlobalTransform,
            &'static InLozo,
        ),
        With<Character>,
    >,
    layouts: Res<'w, Assets<TextureAtlasLayout>>,
    commands: Commands<'w, 's>,
}

impl CharacterDespawner<'_, '_> {
    /// Despawns the topmost character of `lozo` whose sprite contains `world_position`,
    /// skipping characters in `removed`.
    pub fn despawn_character_at(
        &mut self,
        lozo: Entity,
        world_position: Vec2,
        removed: &HashSet<Entity>,
    ) -> Option<Entity> {
        let sprites = self
            .characters
            .iter()
            .filter(|(entity, _, _, in_lozo)| in_lozo.entity() == lozo && !removed.contains(entity))
            .map(|(entity, sprite, transform, _)| (entity, sprite, transform));
        let (entity, _) = topmost_sprite_at(sprites, world_position, &self.layouts)?;

        self.commands.entity(entity).despawn();
        Some(entity)
    }
}
