use bevy::{asset::io::AssetSourceBuilder, prelude::*};
use bevy_elf::RonAssetLoader;
use engine::progress::{ProgressPlugin, ProgressScreen, ProgressState};

use animation::SpriteAnimationPlugin;
use character::CharacterPlugin;
use object::GameObjectPlugin;
use tile::TilePlugin;
use ui::UiPlugin;

use lozo::LozoPlugin;

use crate::edit::EditPlugin;

mod animation;
mod character;
mod edit;
mod io;
mod lozo;
mod object;
mod tile;
mod ui;

fn main() {
    App::new()
        .register_asset_source(
            "editor",
            AssetSourceBuilder::platform_default("editor/assets", None),
        )
        .register_asset_source(
            "game",
            AssetSourceBuilder::platform_default("game/assets", None),
        )
        .add_plugins((
            DefaultPlugins.set(ImagePlugin::default_nearest()),
            ProgressPlugin,
            UiPlugin,
            EditPlugin,
            TilePlugin,
            CharacterPlugin,
            GameObjectPlugin,
            SpriteAnimationPlugin,
            LozoPlugin,
        ))
        .init_asset_loader::<RonAssetLoader<TextureAtlasLayout>>()
        .add_systems(Startup, spawn_progress_screen)
        .add_systems(OnEnter(ProgressState::Finished), remove_progress_screen)
        .run();
}

fn spawn_progress_screen(mut commands: Commands) {
    commands.spawn(ProgressScreen);
}

fn remove_progress_screen(mut commands: Commands, query: Query<Entity, With<ProgressScreen>>) {
    for entity in query.iter() {
        commands.entity(entity).despawn();
    }
}
