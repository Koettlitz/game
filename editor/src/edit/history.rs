use bevy::prelude::*;
use std::mem;

pub trait Edit: Send + Sync + 'static {
    /// Applies the action and returns the one that undoes it, or None if nothing changed.
    fn apply(self: Box<Self>, world: &mut World) -> Result<Option<Box<dyn Edit>>>;
}

#[derive(Message)]
pub struct Undo;

pub fn undo(world: &mut World) -> Result {
    let undos: usize = world.resource_mut::<Messages<Undo>>().drain().count();

    for _ in 0..undos {
        let Some(action) = world.resource_mut::<EditHistory>().undo.pop() else {
            return Ok(());
        };
        if let Some(inverse) = action.apply(world)? {
            world.resource_mut::<EditHistory>().redo.push(inverse);
        }
    }

    Ok(())
}

#[derive(Message)]
pub struct Redo;

pub fn redo(world: &mut World) -> Result {
    let redos: usize = world.resource_mut::<Messages<Redo>>().drain().count();

    for _ in 0..redos {
        let Some(action) = world.resource_mut::<EditHistory>().redo.pop() else {
            return Ok(());
        };
        if let Some(inverse) = action.apply(world)? {
            world.resource_mut::<EditHistory>().undo.push(inverse);
        }
    }
    Ok(())
}

#[derive(Resource, Default)]
pub struct EditHistory {
    undo: Vec<Box<dyn Edit>>,
    redo: Vec<Box<dyn Edit>>,
}

impl EditHistory {
    pub fn record(&mut self, inverse: Box<dyn Edit>) {
        self.undo.push(inverse);
        self.redo.clear();
    }

    pub fn start_batch(&mut self) -> Batch {
        Batch {
            ops: Vec::new(),
            history: self,
        }
    }
}

pub struct Batch<'a> {
    ops: Vec<Box<dyn Edit>>,
    history: &'a mut EditHistory,
}

impl Batch<'_> {
    pub fn record(&mut self, edit: impl Edit) {
        self.ops.push(Box::new(edit));
    }
}

impl Drop for Batch<'_> {
    fn drop(&mut self) {
        if self.ops.is_empty() {
            return;
        }

        let mut ops = mem::take(&mut self.ops);
        ops.reverse();
        self.history.record(Box::new(ops));
    }
}

impl Edit for Vec<Box<dyn Edit>> {
    fn apply(self: Box<Self>, world: &mut World) -> Result<Option<Box<dyn Edit>>> {
        let mut inverses = Vec::new();

        for edit in self.into_iter() {
            if let Some(inverse) = edit.apply(world)? {
                inverses.push(inverse);
            }
        }

        inverses.reverse();
        Ok(Some(Box::new(inverses)))
    }
}
