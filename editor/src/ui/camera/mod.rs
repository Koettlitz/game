use bevy::{
    ecs::system::SystemParam, input::mouse::MouseWheel, math::FloatPow, prelude::*,
    window::PrimaryWindow,
};

use crate::ui::camera::render_target::PixelPerfectRenderPlugin;

mod render_target;

const MIN_ZOOM: f32 = 0.08;
const MAX_ZOOM: f32 = 10.0;
const ZOOM_SPEED: f32 = 0.1;

pub use render_target::{FinalCamera, WorldCamera};

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(PixelPerfectRenderPlugin)
            .add_systems(PreUpdate, detect_camera_movement)
            .add_systems(Update, (update_movement, apply_movement, scroll).chain());
    }
}

#[derive(SystemParam)]
pub struct ScreenToWorld<'w, 's> {
    world_camera: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<WorldCamera>>,
    window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
}

impl<'w, 's> ScreenToWorld<'w, 's> {
    pub fn screen_to_world(&self, cursor_pos: Vec2) -> Result<Vec2> {
        let (camera, camera_transform) = self.world_camera.single()?;
        let window = self.window.single()?;

        let target_size = camera
            .logical_target_size()
            .ok_or("world camera has no target size yet")?;

        // Window logical pixels -> render-target texels.
        let target_pos = cursor_pos / window.size() * target_size;

        camera
            .viewport_to_world_2d(camera_transform, target_pos)
            .map_err(|e| format!("could not convert screen to world coords - {e}").into())
    }
}

#[derive(Component)]
pub struct CameraMovement {
    pub up: bool,
    pub left: bool,
    pub right: bool,
    pub down: bool,
    timer: Timer,
    min_velocity: f32,
    max_addition: f32,
}

impl Default for CameraMovement {
    fn default() -> Self {
        Self {
            timer: Timer::from_seconds(4.0, TimerMode::Once),
            up: false,
            left: false,
            right: false,
            down: false,
            min_velocity: 16.0,
            max_addition: 100.0,
        }
    }
}

impl CameraMovement {
    fn translation(&self) -> Vec3 {
        let mut translation = Vec3::default();
        if self.up && !self.down {
            translation += Vec3::Y;
        } else if self.down && !self.up {
            translation -= Vec3::Y;
        }
        if self.left && !self.right {
            translation -= Vec3::X;
        } else if self.right && !self.left {
            translation += Vec3::X;
        }
        let velocity = self.min_velocity + self.max_addition * self.timer.fraction().cubed();
        translation.clamp_length(velocity, velocity)
    }

    fn moving(&self) -> bool {
        (self.up ^ self.down) || (self.left ^ self.right)
    }
}

fn detect_camera_movement(
    keys: Res<ButtonInput<KeyCode>>,
    camera: Single<&mut CameraMovement, (With<Camera2d>, With<WorldCamera>)>,
) {
    let mut movement = camera.into_inner();
    movement.up = keys.pressed(KeyCode::ArrowUp);
    movement.left = keys.pressed(KeyCode::ArrowLeft);
    movement.right = keys.pressed(KeyCode::ArrowRight);
    movement.down = keys.pressed(KeyCode::ArrowDown);
}

fn update_movement(
    mut query: Query<&mut CameraMovement>,
    time: Res<Time>,
    mut moving: Local<bool>,
) {
    for mut movement in &mut query {
        if !*moving && movement.moving() {
            movement.timer.reset();
        }
        *moving = movement.moving();
        if *moving {
            movement.timer.tick(time.delta());
        }
    }
}

fn apply_movement(mut query: Query<(&mut Transform, &CameraMovement)>) {
    for (mut transform, movement) in &mut query {
        if movement.moving() {
            transform.translation += movement.translation();
            transform.translation = transform.translation.round();
        }
    }
}

fn scroll(
    mut mouse_wheel_reader: MessageReader<MouseWheel>,
    buttons: Res<ButtonInput<KeyCode>>,
    mut camera: Query<&mut Projection, (With<Camera2d>, With<FinalCamera>)>,
) -> Result {
    if !buttons.pressed(KeyCode::ControlLeft) && !buttons.pressed(KeyCode::ControlRight) {
        mouse_wheel_reader.clear();
        return Ok(());
    }

    let Projection::Orthographic(ref mut projection) = *camera.single_mut()? else {
        error!("scrolling not implemented for non orthographic projection");
        mouse_wheel_reader.clear();
        return Ok(());
    };

    for msg in mouse_wheel_reader.read() {
        projection.scale = (projection.scale - msg.y * ZOOM_SPEED).clamp(MIN_ZOOM, MAX_ZOOM);
    }

    Ok(())
}
