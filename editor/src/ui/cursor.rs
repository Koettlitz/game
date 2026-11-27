use bevy::{
    input::mouse::MouseMotion,
    prelude::*,
    window::{CursorIcon, PrimaryWindow, SystemCursorIcon},
};
use bevy_elf::AssetRef;
use engine::{
    overworld::{
        character::Orientation,
        tile::{Grid, GridSize, TILE_SIZE, resize_grid},
    },
    progress::ProgressState,
};

use crate::{
    character::asset::CharacterKindAsset,
    object::asset::GameObjectKindAsset,
    tile::{Tile, asset::TileKindAsset},
    ui::{CharacterKindKeyMap, CurrentLozo, GameObjectKindKeyMap, ScreenToWorld, TileKindKeyMap},
};

const CURSOR_SPRITE_ALPHA: f32 = 0.5;
const CURSOR_Z: f32 = 500.0;
const HALF_RESIZE_MARGIN: f32 = 4.0;

pub struct CursorPlugin;

impl Plugin for CursorPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PlaceTile>()
            .add_message::<PlaceObject>()
            .add_message::<RemoveTile>()
            .add_message::<PlaceCharacter>()
            .add_systems(Startup, init_cursor)
            .add_systems(
                PreUpdate,
                (((
                    (
                        update_cursor_position.run_if(resource_exists::<CurrentLozo>),
                        (
                            switch_cursor,
                            update_cursor_on_move.run_if(
                                resource_exists::<CurrentLozo>.and_then(on_message::<CursorMoved>),
                            ),
                        )
                            .chain(),
                    ),
                    (place_tiles, place_object, resize_grid_by_dragging)
                        .run_if(resource_exists::<CurrentLozo>),
                )
                    .chain(),)
                    .run_if(in_state(ProgressState::Finished)),),
            )
            .add_systems(
                PostUpdate,
                update_cursor_sprite.run_if(in_state(ProgressState::Finished)),
            );
    }
}

#[derive(Message)]
pub struct PlaceTile {
    pub lozo_entity: Entity,
    pub world_position: Vec2,
    pub tile_kind: AssetRef<TileKindAsset>,
}

#[derive(Message)]
pub struct RemoveTile {
    pub lozo_entity: Entity,
    pub world_position: Vec2,
}

#[derive(Message)]
pub struct PlaceObject {
    pub lozo_entity: Entity,
    pub world_position: Vec2,
    pub object_kind: AssetRef<GameObjectKindAsset>,
}

#[derive(Message)]
pub struct PlaceCharacter {
    pub lozo_entity: Entity,
    pub world_position: Vec2,
    pub character_kind: AssetRef<CharacterKindAsset>,
    pub orientation: Orientation,
}

#[derive(Component, Default, Debug)]
#[require(Visibility, Transform)]
enum Cursor {
    #[default]
    Default,
    Resize(ResizeCursor),
    GroundTile(AssetRef<TileKindAsset>),
    Object(AssetRef<GameObjectKindAsset>),
    Character {
        asset: AssetRef<CharacterKindAsset>,
        orientation: Orientation,
    },
}

impl PartialEq for Cursor {
    fn eq(&self, other: &Self) -> bool {
        match self {
            Self::Default => matches!(other, Self::Default),
            Self::Resize(resize) => {
                if let Self::Resize(other) = other {
                    resize == other
                } else {
                    false
                }
            }
            Self::GroundTile(kind) => {
                if let Self::GroundTile(other) = other {
                    kind.id() == other.id()
                } else {
                    false
                }
            }
            Self::Object(kind) => {
                if let Self::Object(other) = other {
                    kind.id() == other.id()
                } else {
                    false
                }
            }
            Self::Character { asset, orientation } => {
                if let Self::Character {
                    asset: other_asset,
                    orientation: other_orientation,
                } = other
                {
                    asset.id() == other_asset.id() && orientation == other_orientation
                } else {
                    false
                }
            }
        }
    }
}

impl Cursor {
    fn can_switch_to_resize(&self, mouse: &ButtonInput<MouseButton>) -> bool {
        match self {
            Cursor::Default => true,
            Cursor::Resize(_) => !mouse.pressed(MouseButton::Left),
            _ => false,
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum ResizeCursor {
    Top,
    Left,
    Right,
    Bottom,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl ResizeCursor {
    /// World space (y up): `min` is the bottom-left corner, `max` the top-right.
    fn from_position(cursor: Vec2, a: Vec2, b: Vec2) -> Option<Self> {
        #[derive(Clone, Copy, Debug)]
        enum Edge {
            Min,
            Max,
        }

        // Normalize so it doesn't matter which corners were passed in.
        let (min, max) = (a.min(b), a.max(b));

        let near = |position: f32, edge: f32| (position - edge).abs() <= HALF_RESIZE_MARGIN;
        let within = |position: f32, lo: f32, hi: f32| {
            position >= lo - HALF_RESIZE_MARGIN && position <= hi + HALF_RESIZE_MARGIN
        };
        let classify = |position: f32, lo: f32, hi: f32| {
            if near(position, lo) {
                Some(Edge::Min)
            } else if near(position, hi) {
                Some(Edge::Max)
            } else {
                None
            }
        };

        // Min = left / bottom, Max = right / top.
        let horizontal =
            classify(cursor.x, min.x, max.x).filter(|_| within(cursor.y, min.y, max.y));
        let vertical = classify(cursor.y, min.y, max.y).filter(|_| within(cursor.x, min.x, max.x));

        match (horizontal, vertical) {
            (Some(Edge::Min), Some(Edge::Min)) => Some(Self::BottomLeft),
            (Some(Edge::Min), Some(Edge::Max)) => Some(Self::TopLeft),
            (Some(Edge::Max), Some(Edge::Min)) => Some(Self::BottomRight),
            (Some(Edge::Max), Some(Edge::Max)) => Some(Self::TopRight),
            (Some(Edge::Min), None) => Some(Self::Left),
            (Some(Edge::Max), None) => Some(Self::Right),
            (None, Some(Edge::Min)) => Some(Self::Bottom),
            (None, Some(Edge::Max)) => Some(Self::Top),
            (None, None) => None,
        }
    }

    fn outward_signs(self) -> IVec2 {
        use ResizeCursor::*;
        match self {
            Left => IVec2::new(-1, 0),
            Right => IVec2::new(1, 0),
            Top => IVec2::new(0, 1),
            Bottom => IVec2::new(0, -1),
            TopLeft => IVec2::new(-1, 1),
            TopRight => IVec2::new(1, 1),
            BottomLeft => IVec2::new(-1, -1),
            BottomRight => IVec2::new(1, -1),
        }
    }

    fn icon(&self) -> SystemCursorIcon {
        match self {
            Self::Top | Self::Bottom => SystemCursorIcon::NsResize,
            Self::Left | Self::Right => SystemCursorIcon::EwResize,
            Self::TopLeft => SystemCursorIcon::NwResize,
            Self::TopRight => SystemCursorIcon::NeResize,
            Self::BottomLeft => SystemCursorIcon::SwResize,
            Self::BottomRight => SystemCursorIcon::SeResize,
        }
    }
}

fn init_cursor(mut commands: Commands) {
    commands.spawn(Cursor::default());
}

fn update_cursor_position(
    mut cursor: Query<&mut Transform, With<Cursor>>,
    current_lozo: Res<CurrentLozo>,
    grid_size: Query<&GridSize>,
    window: Query<&Window, With<PrimaryWindow>>,
    screen_to_world: ScreenToWorld,
) -> Result {
    if let Some(cursor_position) = window.single()?.cursor_position() {
        let world_position = screen_to_world.screen_to_world(cursor_position)?;

        cursor.single_mut()?.translation = grid_size
            .get(current_lozo.entity())?
            .snap_to_tile(world_position)
            .extend(CURSOR_Z);
    }

    Ok(())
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
                *cursor.single_mut()? = Cursor::GroundTile(handle.clone());
            }
        }
    }

    Ok(())
}

fn update_cursor_on_move(
    mut cursor: Query<&mut Cursor>,
    mouse_btn: Res<ButtonInput<MouseButton>>,
    current_lozo: Res<CurrentLozo>,
    grid_size: Query<&GridSize>,
    window: Query<&Window, With<PrimaryWindow>>,
    screen_to_world: ScreenToWorld,
) -> Result {
    if !cursor.single()?.can_switch_to_resize(&mouse_btn) {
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
        let new_value = Cursor::Resize(resize_cursor);
        if *cursor.single()? != new_value {
            *cursor.single_mut()? = Cursor::Resize(resize_cursor);
        }
    } else {
        if matches!(*cursor.single()?, Cursor::Resize(_)) {
            *cursor.single_mut()? = Cursor::Default;
        }
    }

    Ok(())
}

fn update_cursor_sprite(
    cursor: Query<(Entity, &Cursor, Option<&Children>), Changed<Cursor>>,
    window: Query<Entity, With<PrimaryWindow>>,
    mut commands: Commands,
) -> Result {
    for (entity, cursor, children) in cursor {
        if let Some(children) = children {
            for child in children {
                commands.entity(*child).despawn();
            }
        }

        match *cursor {
            Cursor::GroundTile(ref tile_kind) => {
                commands.entity(entity).remove::<CursorIcon>();
                commands.trigger(SpawnCursorSprite::new(entity, tile_kind.handle().clone()));
            }
            Cursor::Object(ref object_handle) => {
                commands.entity(entity).remove::<CursorIcon>();
                commands.trigger(SpawnCursorSprite::new(
                    entity,
                    object_handle.handle().clone(),
                ));
            }
            Cursor::Character { ref asset, .. } => {
                commands.entity(entity).remove::<CursorIcon>();
                commands.trigger(SpawnCursorSprite::new(entity, asset.handle().clone()));
            }
            Cursor::Resize(resize) => {
                commands
                    .entity(window.single()?)
                    .insert(CursorIcon::from(resize.icon()));
            }
            Cursor::Default => {
                commands
                    .entity(window.single()?)
                    .insert(CursorIcon::default());
            }
        }
    }

    Ok(())
}

#[derive(Event)]
pub struct SpawnCursorSprite<A: Asset> {
    pub cursor: Entity,
    pub asset: Handle<A>,
    pub alpha: f32,
}

impl<A: Asset> SpawnCursorSprite<A> {
    fn new(cursor: Entity, asset: Handle<A>) -> Self {
        Self {
            cursor,
            asset,
            alpha: CURSOR_SPRITE_ALPHA,
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn place_tiles(
    mut mouse_motion: MessageReader<MouseMotion>,
    screen_to_world: ScreenToWorld,
    window: Query<&Window, With<PrimaryWindow>>,
    mouse_btn: Res<ButtonInput<MouseButton>>,
    cursor: Query<(&Cursor, &Transform)>,
    current_lozo: Res<CurrentLozo>,
    mut place_tile_writer: MessageWriter<PlaceTile>,
    mut remove_tile_writer: MessageWriter<RemoveTile>,
) -> Result {
    let left_pressed = mouse_btn.pressed(MouseButton::Left);
    let right_pressed = mouse_btn.pressed(MouseButton::Right);
    if !left_pressed && !right_pressed {
        return Ok(());
    }

    let (Cursor::GroundTile(tile_kind), cursor_transform) = cursor.single()? else {
        return Ok(());
    };

    if let Some(mouse_motion) = mouse_motion.read().next() {
        let window = window.single()?;
        let Some(cursor_position) = window.cursor_position() else {
            return Ok(());
        };

        let delta = mouse_motion.delta * window.scale_factor();
        let mut starting_pos = cursor_position - delta;
        let tile_step_size = TILE_SIZE as f32;
        let tile_step = mouse_motion
            .delta
            .clamp_length(tile_step_size, tile_step_size);
        let step_count = (delta.length() / tile_step.length()).ceil() as usize;

        for _ in 0..step_count {
            let world_position = screen_to_world.screen_to_world(starting_pos)?;

            if left_pressed {
                place_tile_writer.write(PlaceTile {
                    lozo_entity: current_lozo.entity(),
                    world_position,
                    tile_kind: tile_kind.clone(),
                });
            } else if right_pressed {
                remove_tile_writer.write(RemoveTile {
                    lozo_entity: current_lozo.entity(),
                    world_position,
                });
            }

            starting_pos += tile_step;
        }
    } else {
        let world_position = cursor_transform.translation.truncate();

        if left_pressed {
            place_tile_writer.write(PlaceTile {
                world_position,
                lozo_entity: current_lozo.entity(),
                tile_kind: tile_kind.clone(),
            });
        } else if right_pressed {
            remove_tile_writer.write(RemoveTile {
                world_position,
                lozo_entity: current_lozo.entity(),
            });
        }
    }

    Ok(())
}

fn place_object(
    cursor: Query<(&Cursor, &Transform)>,
    mouse_btn: Res<ButtonInput<MouseButton>>,
    current_lozo: Res<CurrentLozo>,
    mut place_object_message_writer: MessageWriter<PlaceObject>,
    mut place_character_message_writer: MessageWriter<PlaceCharacter>,
) -> Result {
    if !mouse_btn.just_pressed(MouseButton::Left) {
        return Ok(());
    }
    let (cursor, cursor_transform) = cursor.single()?;

    match cursor {
        Cursor::Object(object_kind) => {
            place_object_message_writer.write(PlaceObject {
                lozo_entity: current_lozo.entity(),
                world_position: cursor_transform.translation.truncate(),
                object_kind: object_kind.clone(),
            });
        }
        Cursor::Character { asset, orientation } => {
            place_character_message_writer.write(PlaceCharacter {
                lozo_entity: current_lozo.entity(),
                character_kind: asset.clone(),
                world_position: cursor_transform.translation.truncate(),
                orientation: *orientation,
            });
        }
        _ => {}
    }

    Ok(())
}

#[derive(Clone, Copy)]
struct ResizeDrag {
    handle: ResizeCursor,
    /// Snapped cursor position when the button went down (world space).
    start: Vec2,
    start_size: UVec2,
    /// Tiles already applied per axis, per side (outward positive).
    applied: IVec2,
}

fn resize_grid_by_dragging(
    cursor_query: Query<(&Cursor, &Transform)>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut grids: Query<(&mut GridSize, &mut Grid<Option<Entity>>)>,
    current_lozo: Res<CurrentLozo>,
    mut drag: Local<Option<ResizeDrag>>,
    tile_query: Query<&Tile>,
    mut commands: Commands,
) -> Result {
    if !buttons.pressed(MouseButton::Left) {
        *drag = None;
        return Ok(());
    }

    for (cursor, transform) in cursor_query {
        let position = transform.translation.truncate();
        let (mut grid_size, mut grid) = grids.get_mut(current_lozo.entity())?;

        let Some(state) = drag.as_mut() else {
            // Start a drag only on the frame the button goes down over a handle.
            if buttons.just_pressed(MouseButton::Left) {
                if let Cursor::Resize(handle) = cursor {
                    *drag = Some(ResizeDrag {
                        handle: *handle,
                        start: position,
                        start_size: grid_size.as_uvec2(),
                        applied: IVec2::ZERO,
                    });
                }
            }
            continue;
        };

        // Whole tiles dragged since the press; the snapped cursor moves in tile steps.
        let tiles = ((position - state.start) / TILE_SIZE as f32)
            .round()
            .as_ivec2();

        // How far the dragged edge moved outward, per axis (0 on an axis that isn't dragged).
        // Each side may shrink at most until a 2-tile-wide/high grid remains.
        let min = IVec2::ONE - (state.start_size / 2).as_ivec2();
        let wanted = (tiles * state.handle.outward_signs()).max(min);

        if let Some(removed) = resize_grid(&mut grid, &mut grid_size, wanted - state.applied) {
            for (_, tile_entity) in removed {
                if let Some(tile_entity) = tile_entity {
                    let tile = tile_query.get(tile_entity)?;
                    for sprite in &tile.sprite_stack {
                        commands.entity(*sprite).despawn();
                    }
                    commands.entity(tile_entity).despawn();
                }
            }
            state.applied = wanted;
        }
    }

    Ok(())
}
