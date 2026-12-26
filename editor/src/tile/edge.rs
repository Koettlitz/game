use std::collections::HashSet;

use bevy::prelude::*;
use engine::{
    animation::Animated,
    asset::AssetsExt,
    overworld::tile::{Grid, GridPosition, GridSize},
};

use super::{
    InvalidGridPosition, Tile, TilesChanged,
    asset::{GroundTileVisual, TileEdgeConfig, TileKindAsset, TileKindSpritesheet},
};

pub struct TileVisualsPlugin;
impl Plugin for TileVisualsPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(on_ground_tile_changed)
            .add_observer(update_sprites);
    }
}

#[derive(Event)]
struct UpdateTileSprites {
    lozo_entity: Entity,
    pos: UVec2,
}

fn on_ground_tile_changed(
    event: On<TilesChanged>,
    mut commands: Commands,
    grid_size: Query<&GridSize>,
) -> Result {
    let mut sprites_to_update: HashSet<UVec2> = HashSet::new();

    for position in &event.positions {
        let grid_size = grid_size.get(event.lozo_entity)?;
        let Some(position) = GridPosition::new(*position, grid_size) else {
            error!("invalid position in GroundTilesChangedEvent: {position}");
            continue;
        };

        for neighbor in position.around_inclusive().into_iter().flatten() {
            sprites_to_update.insert(*neighbor);
        }
    }

    for sprite_to_update in sprites_to_update {
        commands.trigger(UpdateTileSprites {
            lozo_entity: event.lozo_entity,
            pos: sprite_to_update,
        });
    }

    Ok(())
}

fn update_sprites(
    event: On<UpdateTileSprites>,
    mut commands: Commands,
    tile_grid: Query<(&Grid<Option<Entity>>, &GridSize)>,
    mut tiles: Query<&'static mut Tile>,
    tile_kinds: Res<Assets<TileKindAsset>>,
    edge_configs: Res<Assets<TileEdgeConfig>>,
) -> Result {
    let (tile_grid, grid_size) = tile_grid.get(event.lozo_entity)?;
    let position =
        GridPosition::new(event.pos, grid_size).ok_or_else(|| InvalidGridPosition(event.pos))?;
    let Some(tile_entity) = tile_grid[position] else {
        return Ok(());
    };
    let (id, tile_kind_asset) = {
        let mut tile = tiles.get_mut(tile_entity)?;
        for old_sprite in tile.sprite_stack.drain(..) {
            commands.entity(old_sprite).despawn();
        }
        (
            tile.kind.id().to_string(),
            tile_kinds.require_handle(tile.kind.handle())?,
        )
    };

    let layers = &edge_configs.require_handle(&tile_kind_asset.edge_config)?
        .edge_cases
        .iter()
        .find(|(req, _)| req.matches(&tile_grid.cursor_at(position).map(|t| t.map(|e| tiles.get(e).into()))).unwrap())
        .expect("no adjacent requirement matched the current surroundings - this should never happen because there needs to be a default")
        .1;

    let mut spawner = TileSpriteSpawner {
        commands: &mut commands,
        tile_kinds: &tile_kinds,
        edge_configs: &edge_configs,
        grid_size,
        tile_grid,
        tiles: &tiles,
    };
    let mut sprite_entities = Vec::new();
    for (z, layer) in layers.iter() {
        if let Some(sprite_entity) =
            spawner.spawn(&id, &position, layer, &tile_kind_asset.spritesheet, z)?
        {
            sprite_entities.push(sprite_entity);
        }
    }

    tiles
        .get_mut(tile_entity)?
        .sprite_stack
        .extend(sprite_entities);
    Ok(())
}

#[derive(Component)]
pub struct TileSprite(String);

impl TileSprite {
    pub fn id(&self) -> &str {
        &self.0
    }
}

struct TileSpriteSpawner<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    tile_kinds: &'a Assets<TileKindAsset>,
    edge_configs: &'a Assets<TileEdgeConfig>,
    grid_size: &'a GridSize,
    tile_grid: &'a Grid<Option<Entity>>,
    tiles: &'a Query<'a, 'a, &'static mut Tile>,
}

impl TileSpriteSpawner<'_, '_, '_> {
    fn spawn(
        &mut self,
        id: &str,
        position: &GridPosition,
        layer: &GroundTileVisual,
        spritesheet: &TileKindSpritesheet,
        z: f32,
    ) -> Result<Option<Entity>> {
        let transform =
            Transform::from_translation(self.grid_size.grid_to_world(position.as_vec2()).extend(z));
        match layer {
            GroundTileVisual::Static(idx) => {
                let atlas = TextureAtlas {
                    layout: spritesheet.layout()?.clone(),
                    index: *idx,
                };
                let sprite = Sprite::from_atlas_image(spritesheet.image().clone(), atlas);
                let entity = self
                    .commands
                    .spawn((TileSprite(id.to_string()), transform, sprite))
                    .id();
                Ok(Some(entity))
            }
            GroundTileVisual::Animated(animation_asset) => {
                let atlas = TextureAtlas {
                    layout: spritesheet.layout()?.clone(),
                    index: 0,
                };
                let sprite = Sprite::from_atlas_image(spritesheet.image().clone(), atlas);
                let entity = self
                    .commands
                    .spawn((
                        TileSprite(id.to_string()),
                        transform,
                        sprite,
                        Animated::by(animation_asset.handle().clone()),
                        AnimationId(animation_asset.id().to_string()),
                    ))
                    .id();
                Ok(Some(entity))
            }
            GroundTileVisual::Neighbor(neighbor) => {
                // copy the shared refs out so the borrows below don't lock `self`
                let (tiles, tile_kinds, edge_configs) =
                    (self.tiles, self.tile_kinds, self.edge_configs);
                let Some(neighbor_position) = position.neighbor(neighbor) else {
                    return Ok(None);
                };
                let Some(neighbor_tile) = &self.tile_grid[neighbor_position] else {
                    return Ok(None);
                };
                let neighbor_tile = tiles.get(*neighbor_tile)?;
                let neighbor_tile_kind = tile_kinds.require_handle(neighbor_tile.kind.handle())?;
                let layer = edge_configs
                    .require_handle(&neighbor_tile_kind.edge_config)?
                    .get_default()
                    .base();
                self.spawn(
                    neighbor_tile.kind.id(),
                    position,
                    layer,
                    &neighbor_tile_kind.spritesheet,
                    z,
                )
            }
        }
    }
}

#[derive(Component)]
pub struct AnimationId(pub String);
