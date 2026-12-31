pub mod animator;
pub mod delay;
pub mod timeline;

use bevy::prelude::*;
use bevy_tweening::{TweenAnim, TweeningPlugin};

/// Wrapper for `bevy_tweening`'s [`TweeningPlugin`](bevy_tweening::TweeningPlugin).
/// Handles cleanup of tweens once they finish.
pub struct TweenPlugin;
impl Plugin for TweenPlugin {
    fn build(&self, app: &mut App) {
        // wrap bevy_tweening's plugin
        app.add_plugins(TweeningPlugin);
        app.add_systems(PostUpdate, clean_tweens);
    }
}

#[derive(Component)]
pub(crate) struct TweenBundle;

fn clean_tweens(
    mut commands: Commands,
    query: Query<Entity, (With<TweenBundle>, Without<TweenAnim>)>,
) {
    // remove the entity
    for e in query {
        commands.entity(e).despawn();
    }
}
