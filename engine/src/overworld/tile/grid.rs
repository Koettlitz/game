use std::fmt::Debug;
use std::fmt::Display;
use std::iter;
use std::ops;
use std::ops::Deref;

use bevy::{ecs::system::SystemParam, prelude::*};
use bevy_elf::FromDef;
use serde::Deserialize;
use serde::Serialize;

use crate::overworld::tile::TILE_SIZE;
use crate::overworld::tile::TILE_SIZE_VEC2;

#[derive(SystemParam)]
pub struct GridCommands<'w, 's>(Commands<'w, 's>);

impl<'w, 's> GridCommands<'w, 's> {
    pub fn spawn_default<T>(&mut self, size: impl Into<UVec2>) -> EntityCommands<'_>
    where
        T: Default + Send + Sync + 'static,
    {
        let size = GridSize(size.into());
        let grid = Grid::<T>::with_size(&size);
        self.0.spawn((grid, size))
    }

    pub fn spawn_with_tile<T>(&mut self, size: impl Into<UVec2>, tile: T) -> EntityCommands<'_>
    where
        T: Copy + Send + Sync + 'static,
    {
        let size = GridSize(size.into());
        let grid = Grid::<T>::with_tile(&size, tile);
        self.0.spawn((grid, size))
    }

    pub fn spawn_from_fn<T>(
        &mut self,
        size: impl Into<UVec2>,
        constructor: impl FnMut(GridPosition) -> T,
    ) -> EntityCommands<'_>
    where
        T: Send + Sync + 'static,
    {
        let size = GridSize(size.into());
        let grid = Grid::from_fn(&size, constructor);
        self.0.spawn((grid, size))
    }

    pub fn spawn_from_fn_result<T>(
        &mut self,
        size: impl Into<UVec2>,
        constructor: impl FnMut(GridPosition) -> Result<T>,
    ) -> Result<EntityCommands<'_>>
    where
        T: Send + Sync + 'static,
    {
        let size = GridSize(size.into());
        let grid = Grid::from_fn_result(&size, constructor)?;
        Ok(self.0.spawn((grid, size)))
    }
}

pub fn create_grid_bundle<T>(
    size: impl Into<UVec2>,
    constructor: impl FnMut(GridPosition) -> Result<T>,
) -> Result<(Grid<T>, GridSize)>
where
    T: Send + Sync + 'static,
{
    let size = GridSize(size.into());
    let grid = Grid::from_fn_result(&size, constructor)?;
    Ok((grid, size))
}

/// Anything that has a 2D position in world space.
pub trait WorldPosition {
    fn world_position(&self) -> Vec2;
}

impl WorldPosition for Vec2 {
    fn world_position(&self) -> Vec2 {
        *self
    }
}

impl WorldPosition for Transform {
    fn world_position(&self) -> Vec2 {
        self.translation.truncate()
    }
}

impl<T: WorldPosition + ?Sized> WorldPosition for &T {
    fn world_position(&self) -> Vec2 {
        (**self).world_position()
    }
}

#[derive(Component, Copy, Clone, Debug)]
pub struct GridSize(UVec2);
impl GridSize {
    pub fn new(width: u32, height: u32) -> Self {
        Self(UVec2::new(width, height))
    }

    pub fn width(&self) -> u32 {
        self.0.x
    }

    pub fn height(&self) -> u32 {
        self.0.y
    }

    pub fn as_uvec2(&self) -> UVec2 {
        self.0
    }

    pub fn as_vec2(&self) -> Vec2 {
        self.0.as_vec2()
    }

    pub fn tile_count(&self) -> u32 {
        self.width() * self.height()
    }

    pub fn min(&self) -> Vec2 {
        let mut min = self.grid_to_world(Vec2::ZERO);
        let half_tile_size = TILE_SIZE as f32 / 2.0;
        min.x -= half_tile_size;
        min.y += half_tile_size;
        min
    }

    pub fn max(&self) -> Vec2 {
        let mut max = self.grid_to_world(self.0.as_vec2());
        let half_tile_size = TILE_SIZE as f32 / 2.0;
        max.x -= half_tile_size;
        max.y += half_tile_size;
        max
    }

    pub fn world_to_grid<'a>(
        &'a self,
        world_position: impl WorldPosition,
    ) -> Option<GridPosition<'a>> {
        let grid_position = self.world_to_grid_unchecked(world_position);
        if self.contains_arbitrary(grid_position) {
            Some(GridPosition {
                pos: grid_position.as_uvec2(),
                grid_size: self,
            })
        } else {
            None
        }
    }

    pub fn world_to_grid_unchecked(&self, world_position: impl WorldPosition) -> Vec2 {
        let world_position = world_position.world_position();
        let half_world_size = self.half_world_size();
        Vec2 {
            x: world_position.x + half_world_size.x,
            y: half_world_size.y - world_position.y,
        } / TILE_SIZE_VEC2
    }

    pub fn grid_to_world(&self, grid_pos: impl Into<Vec2>) -> Vec2 {
        let grid_pos = grid_pos.into();
        let half_size = self.half_world_size();
        let half_tile = TILE_SIZE_VEC2 / 2.0;
        let world_pos = grid_pos * TILE_SIZE_VEC2 + half_tile;
        Vec2 {
            x: world_pos.x - half_size.x,
            y: half_size.y - world_pos.y,
        }
    }

    pub fn snap_to_tile(&self, world_pos: impl Into<Vec2>) -> Vec2 {
        let world_pos = world_pos.into();
        (world_pos / TILE_SIZE_VEC2).floor() * TILE_SIZE_VEC2 + TILE_SIZE_VEC2 / 2.0
    }

    fn half_world_size(&self) -> Vec2 {
        self.0.as_vec2() * TILE_SIZE_VEC2 / 2.0
    }

    pub fn iter_all<'a>(&'a self) -> IterAll<'a> {
        IterAll::new(self)
    }

    pub fn iter_around<'a>(&'a self) -> IterAround<'a> {
        IterAround::new(self)
    }

    pub fn contains_grid_pos(&self, position: impl Into<UVec2>) -> bool {
        let position = position.into();
        position.x < self.width() && position.y < self.height()
    }

    pub fn contains(&self, world_position: impl WorldPosition) -> bool {
        self.contains_arbitrary(self.world_to_grid_unchecked(world_position))
    }

    /// Tells whether `grid_position` in grid space coordinates is inside this grid or not
    pub fn contains_arbitrary(&self, grid_position: impl Into<Vec2>) -> bool {
        let position = grid_position.into();
        position.x >= 0.0
            && position.x < self.width() as f32
            && position.y >= 0.0
            && position.y < self.height() as f32
    }
}

pub struct IterAll<'a> {
    grid_size: &'a GridSize,
    current_pos: Option<UVec2>,
}

impl<'a> IterAll<'a> {
    fn new(grid_size: &'a GridSize) -> Self {
        Self {
            grid_size,
            current_pos: Some(UVec2::splat(0)),
        }
    }
}

impl<'a> Iterator for IterAll<'a> {
    type Item = GridPosition<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let current_pos = self.current_pos.as_mut()?;
        let result = Some(GridPosition {
            pos: *current_pos,
            grid_size: self.grid_size,
        });
        if current_pos.x < self.grid_size.0.x - 1 {
            current_pos.x += 1;
        } else if current_pos.y < self.grid_size.0.y - 1 {
            current_pos.x = 0;
            current_pos.y += 1;
        } else {
            self.current_pos = None;
        }
        result
    }
}

pub struct IterAround<'a> {
    grid_size: &'a GridSize,
    current_pos: Option<UVec2>,
}

impl<'a> IterAround<'a> {
    fn new(grid_size: &'a GridSize) -> Self {
        Self {
            grid_size,
            current_pos: Some(UVec2::splat(0)),
        }
    }
}

impl<'a> Iterator for IterAround<'a> {
    type Item = GridPosition<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let current_pos = self.current_pos.as_mut()?;
        if current_pos.y == 0 {
            if current_pos.x < self.grid_size.width() {
                let grid_pos = GridPosition {
                    pos: *current_pos,
                    grid_size: self.grid_size,
                };
                current_pos.x += 1;
                Some(grid_pos)
            } else {
                current_pos.x = 0;
                current_pos.y = 1;
                Some(GridPosition {
                    pos: *current_pos,
                    grid_size: self.grid_size,
                })
            }
        } else if current_pos.x == 0 {
            if current_pos.y < self.grid_size.height() - 1 {
                current_pos.y += 1;
                let grid_pos = GridPosition {
                    pos: *current_pos,
                    grid_size: self.grid_size,
                };
                Some(grid_pos)
            } else {
                current_pos.x = self.grid_size.width() - 1;
                current_pos.y = 1;
                Some(GridPosition {
                    pos: *current_pos,
                    grid_size: self.grid_size,
                })
            }
        } else if current_pos.y < self.grid_size.height() - 1 {
            current_pos.y += 1;
            let grid_pos = GridPosition {
                pos: *current_pos,
                grid_size: self.grid_size,
            };
            Some(grid_pos)
        } else {
            current_pos.x -= 1;
            let next = Some(GridPosition {
                pos: UVec2::new(current_pos.x, self.grid_size.height() - 1),
                grid_size: self.grid_size,
            });
            if current_pos.x == 1 {
                self.current_pos = None;
            }
            next
        }
    }
}

impl From<GridSize> for UVec2 {
    fn from(value: GridSize) -> Self {
        value.0
    }
}

#[derive(Component, Default)]
pub struct Grid<T>(Vec<T>);

impl<T: Default> Grid<T> {
    fn with_size(size: &GridSize) -> Self {
        Self::from_fn(size, |_| T::default())
    }
}

impl<T: Copy> Grid<T> {
    fn with_tile(size: &GridSize, tile: T) -> Self {
        Self(iter::repeat_n(tile, (size.width() * size.height()) as usize).collect())
    }
}

impl<T> Grid<T> {
    fn from_fn(size: &GridSize, mut constructor: impl FnMut(GridPosition) -> T) -> Self {
        Self::from_fn_result(size, |pos| Ok(constructor(pos))).unwrap()
    }

    fn from_fn_result(
        size: &GridSize,
        mut constructor: impl FnMut(GridPosition) -> Result<T>,
    ) -> Result<Self> {
        let mut tiles = Vec::with_capacity((size.width() * size.height()) as usize);
        for pos in size.iter_all() {
            tiles.push(constructor(pos)?);
        }
        Ok(Self(tiles))
    }

    pub fn cursor_at<'a>(&'a self, position: GridPosition<'a>) -> GridCursor<'a, &'a Self> {
        GridCursor {
            position,
            source: self,
        }
    }
}

impl<T: Default> Grid<T> {
    pub fn grow_to_fit(
        &mut self,
        size: &mut GridSize,
        world_positions: impl IntoIterator<Item = Vec2>,
    ) -> bool {
        let mut min = Vec2::splat(0.0);
        let mut max = size.as_vec2();

        for pos in world_positions {
            let pos = size.world_to_grid_unchecked(pos);

            min.x = min.x.min(pos.x);
            min.y = min.y.min(pos.y);

            max.x = max.x.max(pos.x);
            max.y = max.y.max(pos.y);
        }

        min = min.floor(); // e.g. -0.23 -> -1.0
        let excess = (max - size.as_vec2()).ceil();

        let extensions = IVec2 {
            x: min.x.abs().max(excess.x) as i32,
            y: min.y.abs().max(excess.y) as i32,
        };
        resize_grid(self, size, extensions).is_some()
    }
}

impl<T> ops::Index<GridIndex> for Grid<T> {
    type Output = T;

    fn index(&self, index: GridIndex) -> &Self::Output {
        &self.0[index.0]
    }
}

impl<T> ops::IndexMut<GridIndex> for Grid<T> {
    fn index_mut(&mut self, index: GridIndex) -> &mut Self::Output {
        &mut self.0[index.0]
    }
}

impl<T> ops::Index<GridPosition<'_>> for Grid<T> {
    type Output = T;

    fn index(&self, position: GridPosition) -> &Self::Output {
        &self[GridIndex::from_position(position)]
    }
}

impl<T> ops::IndexMut<GridPosition<'_>> for Grid<T> {
    fn index_mut(&mut self, position: GridPosition) -> &mut Self::Output {
        &mut self[GridIndex::from_position(position)]
    }
}

impl<'a, T> GridLookup for &'a Grid<T> {
    type Item = &'a T;

    fn lookup(&self, position: GridPosition) -> Self::Item {
        &self[position]
    }
}

pub trait GridLookup {
    type Item;

    fn lookup(&self, position: GridPosition) -> Self::Item;
}

pub struct GridCursor<'a, L> {
    position: GridPosition<'a>,
    source: L,
}

impl<'a, T, L> Debug for GridCursor<'a, L>
where
    T: Debug,
    L: GridLookup<Item = T>,
{
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{{\n\ttop_left: {:?},\n\ttop: {:?},\n\ttop_right: {:?},\n\tleft: {:?},\n\tself: {:?},\n\tright: {:?},\n\t, bottom_left: {:?},\n\t, bottom: {:?},\n\t, bottom_right: {:?},\n}}",
            self.top_left(),
            self.top(),
            self.top_right(),
            self.left(),
            self.get(),
            self.right(),
            self.bottom_left(),
            self.bottom(),
            self.bottom_right()
        )
    }
}

impl<'a, L: GridLookup> GridCursor<'a, L> {
    pub fn map<F, U>(self, map: F) -> GridCursor<'a, Mapped<L, F>>
    where
        F: Fn(L::Item) -> U,
    {
        GridCursor {
            position: self.position,
            source: Mapped {
                inner: self.source,
                map,
            },
        }
    }

    pub fn around_exclusive(&self) -> [Option<L::Item>; 8] {
        [
            self.top_left(),
            self.top(),
            self.top_right(),
            self.left(),
            self.right(),
            self.bottom_left(),
            self.bottom(),
            self.bottom_right(),
        ]
    }

    pub fn around_inclusive(&self) -> [Option<L::Item>; 9] {
        [
            self.top_left(),
            self.top(),
            self.top_right(),
            self.left(),
            Some(self.get()),
            self.right(),
            self.bottom_left(),
            self.bottom(),
            self.bottom_right(),
        ]
    }

    pub fn neighbor(&self, neighbor: &Neighbor) -> Option<L::Item> {
        self.position
            .neighbor(neighbor)
            .map(|n| self.source.lookup(n))
    }

    pub fn top_left(&self) -> Option<L::Item> {
        self.position.top_left().map(|p| self.source.lookup(p))
    }

    pub fn top(&self) -> Option<L::Item> {
        self.position.top().map(|p| self.source.lookup(p))
    }

    pub fn top_right(&self) -> Option<L::Item> {
        self.position.top_right().map(|p| self.source.lookup(p))
    }

    pub fn left(&self) -> Option<L::Item> {
        self.position.left().map(|p| self.source.lookup(p))
    }

    pub fn get(&self) -> L::Item {
        self.source.lookup(self.position)
    }

    pub fn right(&self) -> Option<L::Item> {
        self.position.right().map(|p| self.source.lookup(p))
    }

    pub fn bottom_left(&self) -> Option<L::Item> {
        self.position.bottom_left().map(|p| self.source.lookup(p))
    }

    pub fn bottom(&self) -> Option<L::Item> {
        self.position.bottom().map(|p| self.source.lookup(p))
    }

    pub fn bottom_right(&self) -> Option<L::Item> {
        self.position.bottom_right().map(|p| self.source.lookup(p))
    }
}

/// Wraps another lookup and post-processes its result.
pub struct Mapped<L, F> {
    inner: L,
    map: F,
}

impl<L: GridLookup, U, F: Fn(L::Item) -> U> GridLookup for Mapped<L, F> {
    type Item = U;

    fn lookup(&self, position: GridPosition) -> U {
        (self.map)(self.inner.lookup(position))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GridPosition<'a> {
    pos: UVec2,
    grid_size: &'a GridSize,
}

impl<'a> From<GridPosition<'a>> for UVec2 {
    fn from(value: GridPosition) -> Self {
        value.pos
    }
}

impl<'a> Deref for GridPosition<'a> {
    type Target = UVec2;

    fn deref(&self) -> &Self::Target {
        &self.pos
    }
}

impl<'a> Display for GridPosition<'a> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.pos)
    }
}

impl<'a> GridPosition<'a> {
    pub fn new(position: impl Into<UVec2>, grid_size: &'a GridSize) -> Option<Self> {
        let position = position.into();
        if grid_size.contains_grid_pos(position) {
            Some(Self {
                pos: position,
                grid_size,
            })
        } else {
            None
        }
    }

    pub fn as_index(self) -> GridIndex {
        GridIndex::from_position(self)
    }

    pub fn as_uvec2(&self) -> UVec2 {
        self.pos
    }

    pub fn to_world_pos(&self) -> Vec2 {
        self.grid_size.grid_to_world(self.as_vec2())
    }

    pub fn around_exclusive(&self) -> [Option<Self>; 8] {
        [
            self.top_left(),
            self.top(),
            self.top_right(),
            self.left(),
            self.right(),
            self.bottom_left(),
            self.bottom(),
            self.bottom_right(),
        ]
    }

    pub fn around_inclusive(&self) -> [Option<Self>; 9] {
        [
            self.top_left(),
            self.top(),
            self.top_right(),
            self.left(),
            Some(*self),
            self.right(),
            self.bottom_left(),
            self.bottom(),
            self.bottom_right(),
        ]
    }

    pub fn reachable_neigbors(&self) -> [Option<Self>; 4] {
        [self.top(), self.left(), self.right(), self.bottom()]
    }

    pub fn neighbor(&self, neighbor: &Neighbor) -> Option<Self> {
        self.checked_add_signed(neighbor.as_ivec2())
            .and_then(|p| Self::new(p, self.grid_size))
    }

    pub fn top_left(&self) -> Option<Self> {
        self.checked_sub(UVec2::splat(1))
            .and_then(|p| Self::new(p, self.grid_size))
    }

    pub fn top(&self) -> Option<Self> {
        self.checked_sub(UVec2::Y)
            .and_then(|p| Self::new(p, self.grid_size))
    }

    pub fn top_right(&self) -> Option<Self> {
        self.checked_sub(UVec2::Y)
            .map(|p| p + UVec2::X)
            .and_then(|p| Self::new(p, self.grid_size))
    }

    pub fn left(&self) -> Option<Self> {
        self.checked_sub(UVec2::X)
            .and_then(|p| Self::new(p, self.grid_size))
    }

    pub fn right(&self) -> Option<Self> {
        Self::new(**self + UVec2::X, self.grid_size)
    }

    pub fn bottom_left(&self) -> Option<Self> {
        self.checked_sub(UVec2::X)
            .map(|p| p + UVec2::Y)
            .and_then(|p| Self::new(p, self.grid_size))
    }

    pub fn bottom(&self) -> Option<Self> {
        Self::new(**self + UVec2::Y, self.grid_size)
    }

    pub fn bottom_right(&self) -> Option<Self> {
        Self::new(**self + UVec2::splat(1), self.grid_size)
    }
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub struct GridIndex(usize);
impl GridIndex {
    pub fn from_position(position: GridPosition) -> Self {
        Self((position.y * position.grid_size.width() + position.x) as usize)
    }
}

impl ops::Deref for GridIndex {
    type Target = usize;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(FromDef, Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[elf(def_type(Self))]
pub enum Neighbor {
    TopLeft,
    Top,
    TopRight,
    Left,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Neighbor {
    pub fn as_ivec2(&self) -> IVec2 {
        match self {
            Self::TopLeft => IVec2::splat(-1),
            Self::Top => IVec2::new(0, -1),
            Self::TopRight => IVec2::new(1, -1),
            Self::Left => IVec2::new(-1, 0),
            Self::Right => IVec2::new(1, 0),
            Self::BottomLeft => IVec2::new(-1, 1),
            Self::Bottom => IVec2::new(0, 1),
            Self::BottomRight => IVec2::splat(1),
        }
    }
}

/// Moves *both* opposite edges of each axis by `delta` tiles (positive = grow, negative = shrink).
/// The grid stays centred on the origin and keeps an even size.
///
/// Returns `None` if nothing changed, otherwise the tiles that fell outside the new bounds,
/// paired with their position in the *old* grid (top-left origin).
pub fn resize_grid<T: Default>(
    grid: &mut Grid<T>,
    size: &mut GridSize,
    delta: IVec2,
) -> Option<Vec<(UVec2, T)>> {
    if delta == IVec2::ZERO {
        return None;
    }
    let new_size_signed = size.0.as_ivec2() + delta * 2;
    if new_size_signed.cmplt(IVec2::splat(2)).any() {
        return None; // would leave less than a 2x2 grid
    }
    let new_size = GridSize(new_size_signed.as_uvec2());
    let mut new_grid = Grid(
        iter::repeat_with(T::default)
            .take(new_size.tile_count() as usize)
            .collect(),
    );
    let mut removed = Vec::new();

    for (pos, elem) in size.iter_all().zip(grid.0.drain(..)) {
        let new_pos = IVec2::new(pos.x as i32, pos.y as i32) + delta;
        if new_pos.cmplt(IVec2::ZERO).any() || new_pos.cmpge(new_size_signed).any() {
            removed.push((UVec2::new(pos.x, pos.y), elem));
            continue;
        }
        new_grid[GridPosition {
            pos: new_pos.as_uvec2(),
            grid_size: &new_size,
        }] = elem;
    }
    *grid = new_grid;
    *size = new_size;
    Some(removed)
}

#[cfg(test)]
mod test {
    use bevy::math::{UVec2, Vec2};

    use super::GridSize;

    const GRID_SIZE: GridSize = GridSize(UVec2::splat(10));

    #[test]
    fn world_origin_maps_to_grid_center() {
        let half_grid_size = GRID_SIZE.0 / 2;
        test_to_grid_pos(Vec2::splat(0.0), half_grid_size);
    }

    #[test]
    fn left_of_world_origin_maps_to_left_of_grid_center() {
        let half_grid_size = GRID_SIZE.0 / 2;
        test_to_grid_pos(
            Vec2::new(-30.0, 0.0),
            half_grid_size.with_x(half_grid_size.x - 1),
        );
    }

    fn test_to_grid_pos(world_position: Vec2, expected: impl Into<UVec2>) {
        let Some(result) = GRID_SIZE.world_to_grid(world_position) else {
            panic!("expected grid center, but got None");
        };
        assert_eq!(*result, expected.into());
    }

    #[test]
    fn iter_around_3x3() {
        test_iter_around(
            &GridSize::new(3, 3),
            vec![
                UVec2::new(0, 0),
                UVec2::new(1, 0),
                UVec2::new(2, 0),
                UVec2::new(0, 1),
                UVec2::new(0, 2),
                UVec2::new(2, 1),
                UVec2::new(2, 2),
                UVec2::new(1, 2),
            ],
        );
    }

    #[test]
    fn iter_around_4x4() {
        test_iter_around(
            &GridSize::new(4, 4),
            vec![
                UVec2::new(0, 0),
                UVec2::new(1, 0),
                UVec2::new(2, 0),
                UVec2::new(3, 0),
                UVec2::new(0, 1),
                UVec2::new(0, 2),
                UVec2::new(0, 3),
                UVec2::new(3, 1),
                UVec2::new(3, 2),
                UVec2::new(3, 3),
                UVec2::new(2, 3),
                UVec2::new(1, 3),
            ],
        );
    }

    fn test_iter_around(grid_size: &GridSize, expected: Vec<UVec2>) {
        let result: Vec<UVec2> = grid_size.iter_around().map(|p| *p).collect();
        assert_eq!(expected, result);
    }
}
