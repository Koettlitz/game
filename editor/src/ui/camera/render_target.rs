//! Renders the game world into an offscreen texture sized to the window's
//! *logical* pixels (1 game-pixel = 1 logical pixel), then displays that
//! texture on a sprite scaled to fill the window. The only place the OS's
//! fractional scale factor (e.g. 1.3125) ever applies is the single, final
//! GPU upscale of that sprite -- it never touches individual sprites.
//! Without this there are visual lines between tile sprites showing because
//! of rounding stuff while rendering the sprites.

use bevy::{
    camera::{RenderTarget, visibility::RenderLayers},
    image::ImageSampler,
    prelude::*,
    render::render_resource::TextureFormat,
};

use crate::ui::camera::CameraMovement;

/// All entities related to the blit (the "display this texture" pass)
/// live on this layer, separate from your game world's default layer (0),
/// so you don't have to touch any of your existing game-world spawns.
const BLIT_LAYER: usize = 1;

/// Renders the game world into an offscreen texture first, which is then rendered to the window
/// to make the sprites look clean without any visual artifacts.
pub struct PixelPerfectRenderPlugin;

impl Plugin for PixelPerfectRenderPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, setup_render_target)
            .add_systems(PostUpdate, resize_render_target);
    }
}

#[derive(Component)]
pub struct WorldCamera;

#[derive(Component)]
pub struct FinalCamera;

#[derive(Resource)]
struct GameTexture {
    image: Handle<Image>,
}

#[derive(Component)]
struct BlitSprite;

fn setup_render_target(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    windows: Query<&Window>,
) {
    let Ok(window) = windows.single() else {
        return;
    };

    let size = render_target_size(window, 1.0);
    let image_handle = images.add(new_render_target_image(size));

    commands.spawn((
        Camera2d,
        Camera {
            order: -1,
            ..default()
        },
        RenderTarget::Image(image_handle.clone().into()),
        CameraMovement::default(),
        WorldCamera,
    ));

    commands.spawn((
        Sprite {
            image: image_handle.clone(),
            ..default()
        },
        RenderLayers::layer(BLIT_LAYER),
        BlitSprite,
    ));

    commands.spawn((Camera2d, RenderLayers::layer(BLIT_LAYER), FinalCamera));

    commands.insert_resource(GameTexture {
        image: image_handle,
    });
}

fn resize_render_target(
    windows: Query<&Window>,
    final_camera: Query<&Projection, With<FinalCamera>>,
    mut world_camera: Query<&mut RenderTarget, With<WorldCamera>>,
    mut blit: Query<&mut Sprite, With<BlitSprite>>,
    mut game_texture: ResMut<GameTexture>,
    mut images: ResMut<Assets<Image>>,
) -> Result {
    let window = windows.single()?;
    let Projection::Orthographic(ortho) = final_camera.single()? else {
        error!("resizing only implemented for orthographic projection");
        return Ok(());
    };

    let size = render_target_size(window, ortho.scale);

    if let Some(image) = images.get(&game_texture.image)
        && image.size() == size
    {
        return Ok(());
    }

    // Gotta recreate the whole image, cause resizing it freezes the whole rendering for some
    // reason
    let new_handle = images.add(new_render_target_image(size));

    *world_camera.single_mut()? = RenderTarget::Image(new_handle.clone().into());
    blit.single_mut()?.image = new_handle.clone();
    game_texture.image = new_handle;

    Ok(())
}

fn new_render_target_image(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(
        size.x,
        size.y,
        TextureFormat::Rgba8Unorm,
        Some(TextureFormat::Rgba8UnormSrgb),
    );
    image.sampler = ImageSampler::nearest();
    image
}

fn render_target_size(window: &Window, scale: f32) -> UVec2 {
    UVec2::new(
        ensure_pixel_perfect_size(window.width() * scale),
        ensure_pixel_perfect_size(window.height() * scale),
    )
}

fn ensure_pixel_perfect_size(size: f32) -> u32 {
    let size = size.round().max(2.0) as u32;
    size - size % 2
}
