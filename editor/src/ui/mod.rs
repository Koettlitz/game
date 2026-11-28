use std::{
    collections::HashMap,
    ops::{Deref, DerefMut},
};

use bevy::log;
use bevy::prelude::*;
use bevy_elf::AssetRef;
use engine::{
    overworld::tile::{GridSize, TILE_SIZE_VEC2},
    progress::ProgressState,
};

use crate::{
    character::asset::{CharacterKindAsset, CharacterKindMap},
    lozo::{ExportLozo, SaveLozo},
    object::asset::{GameObjectKindAsset, GameObjectKindMap},
    tile::asset::{TileKindAsset, TileKindMap},
    ui::{camera::CameraPlugin, cursor::CursorPlugin},
};

pub use camera::ScreenToWorld;
pub use cursor::{PlaceCharacter, PlaceObject, PlaceTile, RemoveTile, SpawnCursorSprite};

mod camera;
pub mod cursor;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((CursorPlugin, CameraPlugin))
            .init_resource::<TileKindKeyMap>()
            .init_resource::<GameObjectKindKeyMap>()
            .init_resource::<CharacterKindKeyMap>()
            .add_observer(on_tile_grid_spawn)
            .add_systems(
                OnEnter(ProgressState::Finished),
                (
                    init_tile_kind_keymap,
                    init_object_kind_keymap,
                    init_character_kind_keymap,
                ),
            )
            .add_systems(
                PreUpdate,
                toggle_grid_lines.run_if(in_state(ProgressState::Finished)),
            )
            .add_systems(
                Update,
                draw_grid_bounds.run_if(in_state(ProgressState::Finished)),
            )
            .add_systems(
                PostUpdate,
                trigger_commands.run_if(
                    in_state(ProgressState::Finished).and_then(resource_exists::<CurrentLozo>),
                ),
            );
    }
}

#[derive(Resource)]
pub struct CurrentLozo(Entity);

impl CurrentLozo {
    pub fn new(entity: Entity) -> Self {
        Self(entity)
    }
}

impl ContainsEntity for CurrentLozo {
    fn entity(&self) -> Entity {
        self.0
    }
}

#[derive(Resource, Default)]
struct CharacterKindKeyMap(HashMap<KeyCode, AssetRef<CharacterKindAsset>>);

#[derive(Resource, Default)]
struct TileKindKeyMap(HashMap<KeyCode, AssetRef<TileKindAsset>>);

#[derive(Resource, Default)]
struct GameObjectKindKeyMap(HashMap<KeyCode, AssetRef<GameObjectKindAsset>>);

fn init_tile_kind_keymap(tile_kind_map: Res<TileKindMap>, mut keymap: ResMut<TileKindKeyMap>) {
    for (id, handle) in tile_kind_map.iter() {
        let keycode = match id.as_str() {
            "grass" => KeyCode::KeyG,
            "water_calm" => KeyCode::KeyC,
            "water_wild" => KeyCode::KeyW,
            "sand" => KeyCode::KeyS,
            _ => {
                warn!("no hard coded key for tile kind {id:?}");
                return;
            }
        };

        keymap
            .0
            .insert(keycode, AssetRef::new(id.clone(), handle.clone()));
    }
}

fn init_object_kind_keymap(
    object_kind_map: Res<GameObjectKindMap>,
    mut keymap: ResMut<GameObjectKindKeyMap>,
) {
    for (id, handle) in object_kind_map.iter() {
        let keycode = match id.as_str() {
            "pokecenter" => KeyCode::KeyC,
            _ => {
                warn!("no hard coded key for game object kind {id:?}");
                continue;
            }
        };
        keymap
            .0
            .insert(keycode, AssetRef::new(id.clone(), handle.clone()));
    }
}

fn init_character_kind_keymap(
    character_kind_map: Res<CharacterKindMap>,
    mut keymap: ResMut<CharacterKindKeyMap>,
) {
    for (id, handle) in character_kind_map.iter() {
        let keycode = match id.as_str() {
            "brendan" => KeyCode::KeyB,
            "pink_kid" => KeyCode::KeyP,
            other => {
                log::warn!("no hard coded key binding for character {other}");
                continue;
            }
        };
        keymap
            .0
            .insert(keycode, AssetRef::new(id.clone(), handle.clone()));
    }
}

#[derive(Component, Default)]
pub struct ShowGridLines(bool);

impl Deref for ShowGridLines {
    type Target = bool;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for ShowGridLines {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl ShowGridLines {
    pub fn toggle(&mut self) {
        **self = !**self;
    }
}

fn on_tile_grid_spawn(event: On<Insert<GridSize>>, mut commands: Commands) {
    commands
        .entity(event.entity)
        .insert(ShowGridLines::default());
}

fn toggle_grid_lines(keys: Res<ButtonInput<KeyCode>>, mut grid_lines: Single<&mut ShowGridLines>) {
    if (keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight))
        && keys.just_pressed(KeyCode::KeyG)
    {
        grid_lines.toggle();
    }
}

fn draw_grid_bounds(mut gizmos: Gizmos, grid: Query<(&GridSize, &ShowGridLines)>) {
    for (grid_size, show_grid_lines) in &grid {
        if **show_grid_lines {
            gizmos
                .grid_2d(
                    Isometry2d::IDENTITY,
                    grid_size.as_uvec2(),
                    TILE_SIZE_VEC2,
                    Color::BLACK,
                )
                .outer_edges();
        } else {
            gizmos.rect_2d(
                Isometry2d::IDENTITY,
                grid_size.as_vec2() * TILE_SIZE_VEC2,
                Color::BLACK,
            );
        }
    }
}

fn trigger_commands(
    keys: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
    current_lozo: Res<CurrentLozo>,
) {
    if keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight) {
        if keys.just_pressed(KeyCode::KeyS) {
            commands.trigger(SaveLozo {
                lozo_entity: current_lozo.entity(),
            });
        }

        if keys.just_pressed(KeyCode::KeyE) {
            commands.trigger(ExportLozo {
                lozo_entity: current_lozo.entity(),
            });
        }
    }
}
