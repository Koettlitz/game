use std::collections::HashMap;

use bevy::{input::mouse::MouseWheel, log, prelude::*, window::PrimaryWindow};
use bevy_elf::AssetRef;
use engine::{
    overworld::{character::Orientation, tile::GridSize},
    progress::ProgressState,
};

use crate::{
    character::asset::{CharacterKindAsset, CharacterKindMap},
    lozo::{ExportLozo, SaveLozo},
    object::asset::{GameObjectKindAsset, GameObjectKindMap},
    tile::asset::{TileKindAsset, TileKindMap},
    ui::{
        CurrentLozo, InputSystems, ScreenToWorld,
        cursor::{ChangeTileBrushSize, Cursor, DEFAULT_TILE_BRUSH_SIZE, ResizeCursor},
    },
};

pub struct PcInputPlugin;

impl Plugin for PcInputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TileKindKeyMap>()
            .init_resource::<GameObjectKindKeyMap>()
            .init_resource::<CharacterKindKeyMap>()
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
                (
                    switch_cursor,
                    lock_resize_cursor_on_mouse_btn_pressed,
                    update_cursor_on_move
                        .run_if(resource_exists::<CurrentLozo>.and_then(on_message::<CursorMoved>)),
                    change_tile_brush_size,
                )
                    .in_set(InputSystems)
                    .chain(),
            )
            .add_systems(
                PostUpdate,
                trigger_commands
                    .run_if(resource_exists::<CurrentLozo>)
                    .in_set(InputSystems),
            )
            .configure_sets(
                PreUpdate,
                InputSystems.run_if(in_state(ProgressState::Finished)),
            );
    }
}

#[derive(Resource, Default)]
pub struct CharacterKindKeyMap(pub HashMap<KeyCode, AssetRef<CharacterKindAsset>>);

#[derive(Resource, Default)]
pub struct TileKindKeyMap(pub HashMap<KeyCode, AssetRef<TileKindAsset>>);

#[derive(Resource, Default)]
pub struct GameObjectKindKeyMap(pub HashMap<KeyCode, AssetRef<GameObjectKindAsset>>);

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

fn switch_cursor(
    keys: Res<ButtonInput<KeyCode>>,
    mut cursor: Query<&mut Cursor>,
    character_kind_keymap: Res<CharacterKindKeyMap>,
    tilekind_keymap: Res<TileKindKeyMap>,
    objectkind_keymap: Res<GameObjectKindKeyMap>,
) -> Result {
    if keys.just_pressed(KeyCode::Escape) {
        *cursor.single_mut()? = Cursor::Default;
    }

    if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
        for key in keys.get_just_pressed() {
            if let Some(handle) = objectkind_keymap.0.get(key) {
                *cursor.single_mut()? = Cursor::Object(handle.clone());
            }
        }
    } else if keys.pressed(KeyCode::AltLeft) || keys.pressed(KeyCode::AltRight) {
        for key in keys.get_just_pressed() {
            if let Some(handle) = character_kind_keymap.0.get(key) {
                *cursor.single_mut()? = Cursor::Character {
                    asset: handle.clone(),
                    orientation: Orientation::default(),
                };
            }
        }
    } else {
        for key in keys.get_just_pressed() {
            if let Some(handle) = tilekind_keymap.0.get(key) {
                let mut cursor = cursor.single_mut()?;
                let size = if let Cursor::GroundTile { size, .. } = *cursor {
                    size
                } else {
                    DEFAULT_TILE_BRUSH_SIZE
                };

                *cursor = Cursor::GroundTile {
                    asset: handle.clone(),
                    size,
                };
            }
        }
    }

    Ok(())
}

fn lock_resize_cursor_on_mouse_btn_pressed(
    mouse_btn: Res<ButtonInput<MouseButton>>,
    mut cursor: Query<&mut Cursor>,
) -> Result {
    let mut cursor = cursor.single_mut()?;
    let pressed = mouse_btn.pressed(MouseButton::Left);

    // Check through `&*cursor` first: a `ref mut` binding on `*cursor` would call
    // `DerefMut` (and mark `Cursor` as changed) every frame, whatever the variant.
    if matches!(*cursor, Cursor::Resize { locked, .. } if locked != pressed)
        && let Cursor::Resize { ref mut locked, .. } = *cursor
    {
        *locked = pressed;
    }

    Ok(())
}

fn update_cursor_on_move(
    mut cursor: Query<&mut Cursor>,
    current_lozo: Res<CurrentLozo>,
    grid_size: Query<&GridSize>,
    window: Query<&Window, With<PrimaryWindow>>,
    screen_to_world: ScreenToWorld,
) -> Result {
    if !cursor.single()?.can_switch_resize() {
        return Ok(());
    }

    let Some(cursor_position) = window.single()?.cursor_position() else {
        return Ok(());
    };

    let cursor_position = screen_to_world.screen_to_world(cursor_position)?;
    let grid_size = grid_size.get(current_lozo.entity())?;

    if let Some(resize_cursor) =
        ResizeCursor::from_position(cursor_position, grid_size.min(), grid_size.max())
    {
        let new_value = Cursor::new_resize(resize_cursor);
        if *cursor.single()? != new_value {
            *cursor.single_mut()? = Cursor::new_resize(resize_cursor);
        }
    } else {
        if matches!(*cursor.single()?, Cursor::Resize { .. }) {
            *cursor.single_mut()? = Cursor::Default;
        }
    }

    Ok(())
}

fn change_tile_brush_size(
    mut mouse_wheel_reader: MessageReader<MouseWheel>,
    buttons: Res<ButtonInput<KeyCode>>,
    mut commands: Commands,
) -> Result {
    if buttons.pressed(KeyCode::ControlRight) || buttons.pressed(KeyCode::ControlLeft) {
        mouse_wheel_reader.clear();
        return Ok(());
    }

    let steps = mouse_wheel_reader
        .read()
        .filter(|msg| msg.y != 0.0)
        .map(|msg| msg.y.signum() as i16)
        .sum();

    if steps != 0 {
        commands.trigger(ChangeTileBrushSize(steps));
    }

    Ok(())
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
