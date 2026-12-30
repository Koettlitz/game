use std::collections::HashSet;

use bevy::prelude::*;
use bevy_elf::AssetRef;
use engine::overworld::{
    character::Orientation,
    tile::{GridSize, snap_to_tile},
};

use crate::{
    character::{CharacterSpawner, DespawnCharacter, asset::CharacterKindAsset},
    tile::{ResizeGrid, TileGrid},
};
use history::{Batch, EditHistory, redo, undo};

mod history;

pub use history::Edit;

pub struct EditPlugin;

impl Plugin for EditPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EditHistory>()
            .add_systems(Update, (place_character, undo, redo).chain());
    }
}

#[derive(Message)]
pub struct PlaceCharacter {
    pub lozo_entity: Entity,
    pub world_position: Vec2,
    pub character_kind: AssetRef<CharacterKindAsset>,
    pub orientation: Orientation,
}

fn place_character(
    mut messages: MessageReader<PlaceCharacter>,
    mut spawner: CharacterSpawner,
    mut grid: Query<(&mut GridSize, &mut TileGrid)>,
    mut edit_history: ResMut<EditHistory>,
) -> Result {
    for PlaceCharacter {
        lozo_entity,
        world_position,
        character_kind,
        orientation,
    } in messages.read()
    {
        let (mut grid_size, mut grid) = grid.get_mut(*lozo_entity)?;
        let mut undo: Batch = edit_history.start_batch();
        if let Some(delta) = grid.grow_to_fit(&mut grid_size, std::iter::once(*world_position)) {
            undo.record(ResizeGrid {
                lozo_entity: *lozo_entity,
                delta: -delta.as_ivec2(),
            });
        }

        let world_position = snap_to_tile(*world_position);
        spawner.spawn_character(
            *lozo_entity,
            world_position,
            character_kind.clone(),
            *orientation,
        )?;

        undo.record(DespawnCharacter {
            lozo: *lozo_entity,
            world_position,
            removed: HashSet::default(),
        });
    }

    Ok(())
}
