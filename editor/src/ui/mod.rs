use std::ops::{Deref, DerefMut};

use bevy::prelude::*;
use engine::{
    overworld::tile::{GridSize, TILE_SIZE_VEC2},
    progress::ProgressState,
};

use crate::ui::{camera::CameraPlugin, cursor::CursorPlugin, pc_input::PcInputPlugin};

pub use camera::ScreenToWorld;
pub use cursor::{
    GridShrunk, PlaceCharacter, PlaceObject, PlaceTile, RemoveTile, SpawnCursorSprite,
};

mod camera;
pub mod cursor;
mod pc_input;

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((PcInputPlugin, CursorPlugin, CameraPlugin))
            .add_observer(on_tile_grid_spawn)
            .add_systems(
                PreUpdate,
                toggle_grid_lines.run_if(in_state(ProgressState::Finished)),
            )
            .add_systems(
                Update,
                draw_grid_bounds.run_if(in_state(ProgressState::Finished)),
            );
    }
}

#[derive(SystemSet, Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct InputSystems;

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
