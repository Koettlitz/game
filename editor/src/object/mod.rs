use std::collections::HashSet;

use crate::ui::{GridShrunk, PlaceObject, SpawnCursorSprite};
use asset::{Door, GameObjectAssetPlugin, GameObjectKindAsset};
use bevy::{ecs::system::SystemParam, prelude::*};
use bevy_elf::AssetRef;
use engine::animation::SpriteAnimationAsset;
use engine::asset::AssetsExt;
use engine::asset::spritesheet::topmost_sprite_at;
use engine::overworld::CHARACTER_LAYER;
use engine::overworld::lozo::{InLozo, LozoCommands};
use engine::overworld::tile::GridSize;
use engine::progress::ProgressState;

pub mod asset;
pub mod io;

pub struct GameObjectPlugin;
impl Plugin for GameObjectPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            GameObjectAssetPlugin,
            io::export::ExportPlugin,
            io::save::GameObjectSavePlugin,
            io::load::GameObjectLoadPlugin,
        ))
        .add_observer(spawn_cursor_sprite)
        .add_observer(remove_objects_outside_grid)
        .add_systems(
            Update,
            place_object.run_if(in_state(ProgressState::Finished)),
        );
    }
}

fn spawn_cursor_sprite(
    event: On<SpawnCursorSprite<GameObjectKindAsset>>,
    object_kinds: Res<Assets<GameObjectKindAsset>>,
    animations: Res<Assets<SpriteAnimationAsset>>,
    mut commands: Commands,
) -> Result {
    let object_kind = object_kinds.require_handle(&event.asset)?;
    let sprites = object_kind.create_sprites(&animations)?;
    let mut parent = if let Some(offset) = object_kind.offset() {
        let offset = commands
            .spawn((
                Visibility::default(),
                Transform::from_translation(offset.extend(0.0)),
            ))
            .id();
        commands.entity(event.parent).add_child(offset);
        commands.entity(offset)
    } else {
        commands.entity(event.parent)
    };

    for (mut sprite, transform) in sprites {
        sprite.color = sprite.color.with_alpha(event.alpha);
        parent.with_child((sprite, transform));
    }

    Ok(())
}

#[derive(SystemParam)]
pub struct GameObjectSpawner<'w, 's> {
    object_kinds: Res<'w, Assets<GameObjectKindAsset>>,
    animations: Res<'w, Assets<SpriteAnimationAsset>>,
    commands: LozoCommands<'w, 's>,
}

impl<'w, 's> GameObjectSpawner<'w, 's> {
    pub fn spawn_object(
        &mut self,
        lozo_entity: Entity,
        world_position: Vec2,
        object_kind: AssetRef<GameObjectKindAsset>,
    ) -> Result<IRect> {
        let kind = self.object_kinds.require_handle(object_kind.handle())?;
        let mut game_object = self.commands.spawn_into_lozo(
            lozo_entity,
            (
                GameObject {
                    kind_ref: object_kind.clone(),
                },
                Transform::from_translation(
                    kind.offset()
                        .map_or_else(|| world_position, |offset| world_position + offset)
                        .extend(CHARACTER_LAYER),
                ),
            ),
        )?;

        for (id_suffix, (sprite, transform)) in kind.create_main_sprites() {
            let id = if let Some(id_suffix) = id_suffix {
                format!("{}_{id_suffix}", object_kind.id())
            } else {
                object_kind.id().to_string()
            };
            game_object.with_child((GameObjectSprite::Main { id }, sprite, transform));
        }

        for (i, (door, (sprite, transform))) in kind
            .create_door_sprites(&self.animations)?
            .into_iter()
            .enumerate()
        {
            game_object.with_child((
                GameObjectSprite::Door {
                    id: format!("{}_door{i}", object_kind.id()),
                    door: door.clone(),
                },
                sprite,
                transform,
            ));
        }

        Ok(kind.collision_box().unwrap_or_default())
    }
}

fn place_object(
    mut message_reader: MessageReader<PlaceObject>,
    object_kinds: Res<Assets<GameObjectKindAsset>>,
    animations: Res<Assets<SpriteAnimationAsset>>,
    mut commands: LozoCommands,
) -> Result {
    for PlaceObject {
        lozo_entity,
        world_position,
        object_kind,
    } in message_reader.read()
    {
        let kind = object_kinds.require_handle(object_kind.handle())?;
        let mut game_object = commands.spawn_into_lozo(
            *lozo_entity,
            (
                GameObject {
                    kind_ref: object_kind.clone(),
                },
                Transform::from_translation(
                    kind.offset()
                        .map_or_else(|| *world_position, |offset| world_position + offset)
                        .extend(CHARACTER_LAYER),
                ),
            ),
        )?;

        for (id_suffix, (sprite, transform)) in kind.create_main_sprites() {
            let id = if let Some(id_suffix) = id_suffix {
                format!("{}_{id_suffix}", object_kind.id())
            } else {
                object_kind.id().to_string()
            };
            game_object.with_child((GameObjectSprite::Main { id }, sprite, transform));
        }

        for (i, (door, (sprite, transform))) in kind
            .create_door_sprites(&animations)?
            .into_iter()
            .enumerate()
        {
            game_object.with_child((
                GameObjectSprite::Door {
                    id: format!("{}_door{i}", object_kind.id()),
                    door: door.clone(),
                },
                sprite,
                transform,
            ));
        }
    }
    Ok(())
}

/// Despawns every object of the shrunk lozo that occupies a tile outside the grid.
fn remove_objects_outside_grid(
    event: On<GridShrunk>,
    grid_size: Query<&GridSize>,
    objects: Query<(Entity, &GameObject, &Transform, &InLozo)>,
    object_kinds: Res<Assets<GameObjectKindAsset>>,
    mut commands: Commands,
) -> Result {
    let grid_size = grid_size.get(event.lozo_entity)?;

    for (entity, game_object, transform, in_lozo) in &objects {
        if in_lozo.entity() != event.lozo_entity {
            continue;
        }
        let kind = object_kinds.require_handle(game_object.kind_ref().handle())?;
        let pos = grid_size.world_to_grid_unchecked(transform).floor();

        let mut occupied = vec![pos];
        if let Some(collision_box) = kind.collision_box() {
            occupied.push(pos + collision_box.min.as_vec2());
            occupied.push(pos + collision_box.max.as_vec2());
        }
        for door in kind.doors() {
            occupied.push(grid_size.world_to_grid_unchecked(
                transform.translation.truncate() + door.offset().as_vec2(),
            ));
        }

        if occupied
            .into_iter()
            .any(|pos| !grid_size.contains_arbitrary(pos))
        {
            commands.entity(entity).despawn();
        }
    }

    Ok(())
}

/// Removes game objects by their sprites' area.
#[derive(SystemParam)]
pub struct GameObjectRemover<'w, 's> {
    objects: Query<'w, 's, (Entity, &'static InLozo, &'static Children), With<GameObject>>,
    sprites: Query<'w, 's, (&'static Sprite, &'static GlobalTransform), With<GameObjectSprite>>,
    layouts: Res<'w, Assets<TextureAtlasLayout>>,
    commands: Commands<'w, 's>,
}

impl GameObjectRemover<'_, '_> {
    /// Despawns the object of `lozo` owning the topmost sprite that contains `world_position`,
    /// skipping objects in `removed` and adding the despawned one to it.
    /// Returns the world area of the hit sprite.
    pub fn remove_at(
        &mut self,
        lozo: Entity,
        world_position: Vec2,
        removed: &mut HashSet<Entity>,
    ) -> Option<Rect> {
        let sprites = self
            .objects
            .iter()
            .filter(|(entity, in_lozo, _)| in_lozo.entity() == lozo && !removed.contains(entity))
            .flat_map(|(entity, _, children)| {
                self.sprites
                    .iter_many(children)
                    .flatten()
                    .map(move |(sprite, transform)| (entity, sprite, transform))
            });
        let (entity, area) = topmost_sprite_at(sprites, world_position, &self.layouts)?;

        self.commands.entity(entity).despawn();
        removed.insert(entity);
        Some(area)
    }
}

#[derive(Component)]
#[require(Visibility, Transform)]
pub struct GameObject {
    kind_ref: AssetRef<GameObjectKindAsset>,
}

impl GameObject {
    pub fn kind_ref(&self) -> &AssetRef<GameObjectKindAsset> {
        &self.kind_ref
    }
}

#[derive(Component, Clone)]
pub enum GameObjectSprite {
    Main { id: String },
    Door { id: String, door: Door },
}

impl GameObjectSprite {
    pub fn id(&self) -> &str {
        match self {
            Self::Main { id } => id,
            Self::Door { id, .. } => id,
        }
    }
}
