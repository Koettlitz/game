use std::collections::HashSet;

use bevy::{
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
    character::{CharacterRemover, asset::CharacterKindAsset},
    object::{GameObjectRemover, asset::GameObjectKindAsset},
    tile::{Tile, asset::TileKindAsset},
    ui::{CurrentLozo, InputSystems, ScreenToWorld},
};

const CURSOR_SPRITE_ALPHA: f32 = 0.5;
const CURSOR_Z: f32 = 500.0;
const HALF_RESIZE_MARGIN: f32 = 4.0;
pub const DEFAULT_TILE_BRUSH_SIZE: u16 = 1;
pub const MAX_TILE_BRUSH_SIZE: u16 = 9;

pub struct CursorPlugin;

impl Plugin for CursorPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PlaceTile>()
            .add_message::<PlaceObject>()
            .add_message::<RemoveTile>()
            .add_message::<PlaceCharacter>()
            .add_observer(change_tile_brush_size)
            .add_systems(Startup, init_cursor)
            .add_systems(
                PreUpdate,
                (
                    update_cursor_position
                        .run_if(resource_exists::<CurrentLozo>)
                        .before(InputSystems),
                    (place, remove, resize_grid_by_dragging).run_if(resource_exists::<CurrentLozo>),
                )
                    .chain()
                    .run_if(in_state(ProgressState::Finished)),
            )
            .add_systems(
                Update,
                update_cursor_sprite.run_if(
                    in_state(ProgressState::Finished).and_then(resource_exists::<CurrentLozo>),
                ),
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

/// Triggered after the grid of `lozo_entity` lost tiles on at least one axis.
#[derive(Event)]
pub struct GridShrunk {
    pub lozo_entity: Entity,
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
pub enum Cursor {
    #[default]
    Default,
    Resize {
        resize: ResizeCursor,
        locked: bool,
    },
    GroundTile {
        asset: AssetRef<TileKindAsset>,
        size: u16,
    },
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
            Self::Resize { resize, .. } => {
                if let Self::Resize {
                    resize: other_resize,
                    ..
                } = other
                {
                    resize == other_resize
                } else {
                    false
                }
            }
            Self::GroundTile {
                asset: this_asset, ..
            } => {
                if let Self::GroundTile {
                    asset: other_asset, ..
                } = other
                {
                    this_asset.id() == other_asset.id()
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
    pub fn new_resize(resize: ResizeCursor) -> Self {
        Cursor::Resize {
            resize,
            locked: false,
        }
    }

    pub fn can_switch_resize(&self) -> bool {
        match self {
            Cursor::Default => true,
            Cursor::Resize { locked, .. } => !locked,
            _ => false,
        }
    }
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum ResizeCursor {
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
    pub fn from_position(cursor: Vec2, a: Vec2, b: Vec2) -> Option<Self> {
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

#[derive(Event)]
pub struct ChangeTileBrushSize(pub i16);

fn change_tile_brush_size(
    event: On<ChangeTileBrushSize>,
    mut cursor: Query<&mut Cursor>,
) -> Result {
    let mut cursor = cursor.single_mut()?;
    // Read through `&*cursor` so change detection only fires on a real change.
    let Cursor::GroundTile { size, .. } = &*cursor else {
        return Ok(());
    };

    let new_size = (*size as i16 + event.0).clamp(1, MAX_TILE_BRUSH_SIZE as i16) as u16;
    if new_size == *size {
        return Ok(());
    }

    if let Cursor::GroundTile { ref mut size, .. } = *cursor {
        *size = new_size;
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
            Cursor::GroundTile {
                ref asset,
                ref size,
            } => {
                commands.entity(entity).remove::<CursorIcon>();

                // Brush around the origin: children are positioned relative to the cursor.
                for tile_offset in brush(IVec2::ZERO, *size) {
                    let sprite_offset = tile_offset.as_vec2() * TILE_SIZE as f32;
                    let transform_entity = commands
                        .spawn((
                            Transform::from_translation(sprite_offset.extend(0.0)),
                            Visibility::Visible,
                        ))
                        .id();

                    commands.entity(entity).add_child(transform_entity);

                    commands.trigger(SpawnCursorSprite::new(
                        transform_entity,
                        asset.handle().clone(),
                    ));
                }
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
            Cursor::Resize { resize, .. } => {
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
    pub parent: Entity,
    pub asset: Handle<A>,
    pub alpha: f32,
}

impl<A: Asset> SpawnCursorSprite<A> {
    fn new(parent: Entity, asset: Handle<A>) -> Self {
        Self {
            parent,
            asset,
            alpha: CURSOR_SPRITE_ALPHA,
        }
    }
}

fn place(
    mouse_btn: Res<ButtonInput<MouseButton>>,
    cursor: Query<(&Cursor, &Transform)>,
    current_lozo: Res<CurrentLozo>,
    mut stroke: Local<Stroke>,
    mut place_tile: MessageWriter<PlaceTile>,
    mut place_object: MessageWriter<PlaceObject>,
    mut place_character: MessageWriter<PlaceCharacter>,
) -> Result {
    if !mouse_btn.pressed(MouseButton::Left) {
        stroke.end();
        return Ok(());
    }
    let (cursor, transform) = cursor.single()?;
    let lozo_entity = current_lozo.entity();

    match cursor {
        Cursor::GroundTile { asset, size } => {
            let Some(line) = stroke.advance(cursor_cell(transform)) else {
                return Ok(()); // nothing new to paint
            };
            for cell in brush_cells(line, *size) {
                place_tile.write(PlaceTile {
                    lozo_entity,
                    world_position: cell_center(cell),
                    tile_kind: asset.clone(),
                });
            }
        }
        Cursor::Object(object_kind) => {
            // Objects (and Characters) are placed one by one - no stroking
            // -> end potentially started tile strokes
            stroke.end();

            if mouse_btn.just_pressed(MouseButton::Left) {
                place_object.write(PlaceObject {
                    lozo_entity,
                    world_position: transform.translation.truncate(),
                    object_kind: object_kind.clone(),
                });
            }
        }
        Cursor::Character { asset, orientation } => {
            // No stroking for characters
            stroke.end();

            if mouse_btn.just_pressed(MouseButton::Left) {
                place_character.write(PlaceCharacter {
                    lozo_entity,
                    character_kind: asset.clone(),
                    world_position: transform.translation.truncate(),
                    orientation: *orientation,
                });
            }
        }
        _ => stroke.end(),
    }

    Ok(())
}

fn remove(
    mouse_btn: Res<ButtonInput<MouseButton>>,
    cursor: Query<(&Cursor, &Transform)>,
    current_lozo: Res<CurrentLozo>,
    mut stroke: Local<Stroke>,
    mut objects: GameObjectRemover,
    mut characters: CharacterRemover,
    mut remove_tile: MessageWriter<RemoveTile>,
) -> Result {
    if !mouse_btn.pressed(MouseButton::Right) {
        stroke.end();
        return Ok(());
    }
    let (cursor, transform) = cursor.single()?;
    let size = match cursor {
        Cursor::GroundTile { size, .. } => *size,
        _ => 1,
    };
    let Some(line) = stroke.advance(cursor_cell(transform)) else {
        return Ok(()); // nothing new to remove
    };
    let cells = brush_cells(line, size);

    let lozo = current_lozo.entity();
    let Stroke {
        protected, removed, ..
    } = &mut *stroke;
    for cell in cells {
        let world_position = cell_center(cell);
        let (area, removes_tiles) = match cursor {
            Cursor::Default | Cursor::Resize { .. } => (
                characters
                    .remove_at(lozo, world_position, removed)
                    .or_else(|| objects.remove_at(lozo, world_position, removed)),
                true,
            ),
            Cursor::GroundTile { .. } => (None, true),
            Cursor::Object(_) => (objects.remove_at(lozo, world_position, removed), false),
            Cursor::Character { .. } => {
                (characters.remove_at(lozo, world_position, removed), false)
            }
        };

        if let Some(area) = area {
            protected.extend(covered_cells(area));
        } else if removes_tiles && !protected.contains(&cell) {
            remove_tile.write(RemoveTile {
                lozo_entity: lozo,
                world_position,
            });
        }
    }

    Ok(())
}

#[derive(Default)]
struct Stroke {
    last: Option<IVec2>,
    /// Cells covered by objects/characters removed in this stroke: their tiles stay.
    protected: HashSet<IVec2>,
    /// Objects/characters removed in this stroke (despawning is deferred).
    removed: HashSet<Entity>,
}

impl Stroke {
    fn end(&mut self) {
        self.last = None;
        self.protected.clear();
        self.removed.clear();
    }

    /// Cells from the previous cursor cell to `current` (both included),
    /// or `None` if the cursor is still in the same cell.
    fn advance(&mut self, current: IVec2) -> Option<impl Iterator<Item = IVec2>> {
        if self.last == Some(current) {
            return None;
        }
        let from = self.last.replace(current).unwrap_or(current);
        Some(line(from, current))
    }
}

/// The tile cell the cursor is in.
fn cursor_cell(transform: &Transform) -> IVec2 {
    (transform.translation.truncate() / TILE_SIZE as f32)
        .floor()
        .as_ivec2()
}

/// World position of the center of `cell`.
fn cell_center(cell: IVec2) -> Vec2 {
    (cell.as_vec2() + 0.5) * TILE_SIZE as f32
}

/// Cells whose center lies inside `rect`, matching how removal hit-tests cell centers.
fn covered_cells(rect: Rect) -> impl Iterator<Item = IVec2> {
    let tile_size = TILE_SIZE as f32;
    let min = (rect.min / tile_size - 0.5).ceil().as_ivec2();
    let max = (rect.max / tile_size - 0.5).floor().as_ivec2();
    (min.y..=max.y).flat_map(move |y| (min.x..=max.x).map(move |x| IVec2::new(x, y)))
}

/// All cells covered by a square brush of `size` moved along `line`.
fn brush_cells(line: impl Iterator<Item = IVec2>, size: u16) -> HashSet<IVec2> {
    let mut cells = HashSet::new();
    for center in line {
        cells.extend(brush(center, size));
    }
    cells
}

/// Bresenham line, both ends included.
fn line(a: IVec2, b: IVec2) -> impl Iterator<Item = IVec2> {
    let d = (b - a).abs();
    let s = (b - a).signum();
    let mut err = d.x - d.y;
    let mut p = a;
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        let out = p;
        if p == b {
            done = true;
            return Some(out);
        }
        let e2 = 2 * err;
        if e2 > -d.y {
            err -= d.y;
            p.x += s.x;
        }
        if e2 < d.x {
            err += d.x;
            p.y += s.y;
        }
        Some(out)
    })
}

/// Square brush. Even sizes lean towards +x/+y.
fn brush(center: IVec2, size: u16) -> impl Iterator<Item = IVec2> {
    let n = size.max(1) as i32;
    let lo = -(n - 1) / 2;
    let hi = lo + n;
    (lo..hi).flat_map(move |dy| (lo..hi).map(move |dx| center + IVec2::new(dx, dy)))
}

#[derive(Clone, Copy)]
struct ResizeDrag {
    resize: ResizeCursor,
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
                if let Cursor::Resize { resize, .. } = cursor {
                    *drag = Some(ResizeDrag {
                        resize: *resize,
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
        let wanted = (tiles * state.resize.outward_signs()).max(min);

        let delta = wanted - state.applied;
        if let Some(removed) = resize_grid(&mut grid, &mut grid_size, delta) {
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

            if delta.cmplt(IVec2::ZERO).any() {
                commands.trigger(GridShrunk {
                    lozo_entity: current_lozo.entity(),
                });
            }
        }
    }

    Ok(())
}
