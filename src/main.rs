use std::time::Duration;

use bevy::{
    prelude::*,
    ui_widgets::{Activate, Button},
};
use bevy_tweening::{
    Delay, Lens, RepeatCount, RepeatStrategy, Tween,
    lens::{UiBackgroundColorLens, UiTransformScaleLens},
};
use tweenutil::{
    TweenPlugin,
    animator::Animator,
    timeline::{OverridePolicy, Timeline},
};

fn main() {
    App::new()
        .add_plugins(DefaultPlugins)
        .add_plugins(TweenPlugin)
        .add_plugins(ExamplePlugin)
        .run();
}

struct ExamplePlugin;
impl Plugin for ExamplePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, startup);
    }
}

fn startup(mut commands: Commands) {
    commands.spawn(Camera2d);
    commands.spawn_scene(make_scene());
}

fn button_pushed_timeline(e: In<Activate>, q: Query<&BackgroundColor>) -> Timeline {
    let current = q.get(e.entity).unwrap().0;

    // stupid thing to invert color
    let new = {
        let Srgba {
            red,
            green,
            blue,
            alpha,
        } = current.to_srgba();
        Color::srgba(1.0 - red, 1.0 - green, 1. - blue, alpha)
    };

    fn make<L, T>(lens: L) -> Tween
    where
        T: 'static,
        L: Lens<T> + Send + Sync + 'static,
    {
        Tween::new(EaseFunction::SineIn, Duration::from_secs_f32(0.05), lens)
    }
    let mut timeline = Timeline::new();
    let mut gross = make(UiBackgroundColorLens {
        start: current,
        end: new,
    });
    gross.set_repeat(RepeatCount::Finite(30), RepeatStrategy::MirroredRepeat);
    timeline
        .with(gross)
        .with(make(UiTransformScaleLens {
            start: Vec2::new(1.0, 1.0),
            end: Vec2::new(2.0, 2.0),
        }))
        .then(Delay::new(Duration::from_millis(500)))
        .then(make(UiBackgroundColorLens {
            start: new,
            end: current,
        }))
        .with(make(UiTransformScaleLens {
            start: Vec2::new(2.0, 2.0),
            end: Vec2::new(1.0, 1.0),
        }))
        .set_policy(OverridePolicy::AllowDuplicate);

    timeline
}

fn stupid_animator() -> Animator {
    Animator::new(button_pushed_timeline)
}

#[derive(Component, Default, Clone)]
#[require(Button, Animator=stupid_animator())]
pub struct StupidLol;

fn make_scene() -> impl Scene {
    bsn! {
        Node {
            flex_direction: FlexDirection::Column,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            row_gap: px(4.0),
            width: vw(100),
            height: vh(100),
        }
        Children [
            Text("Push")
            Node {
                padding: UiRect::all(px(4))
            }
            BackgroundColor(Color::Srgba(Srgba::RED))
            StupidLol
            --
            Text("Other Push, but Better")
            Node {
                padding: UiRect::all(px(4))
            }
            BackgroundColor(Color::Srgba(Srgba::RED))
            StupidLol
        ]
    }
}
