use std::time::Duration;

use bevy::ecs::{component::Component, entity::Entity, system::Commands};
use bevy_tweening::{AnimTarget, BoxedTweenable, TotalDuration, TweenAnim, Tweenable};
use thiserror::Error;

pub mod delay;

#[derive(Error, Debug)]
pub enum TweenError {
    #[error("CompoundTween has no tween children")]
    EmptyTween,
    #[error("Cannot add tweens to CompoundTween due to it only containing infinite tweens")]
    OnlyInfinite,
}

/// Empty and useless component
/// that is used for bevy_tweening
/// to satisfy an unused generic
#[derive(Component)]
struct Nothing;

pub trait Track {
    fn spawn(self, commands: &mut Commands, entity: Entity);
}

impl<T> Track for T
where
    T: Tweenable + 'static,
{
    fn spawn(self, commands: &mut Commands, entity: Entity) {
        commands.spawn((
            TweenAnim::new(self),
            AnimTarget::component::<Nothing>(entity),
        ));
    }
}

pub struct Timeline {
    timeline: Vec<CompoundTween>,
    current_index: usize,
}
impl Timeline {
    pub fn new() -> Timeline {
        Self {
            timeline: vec![CompoundTween::new()],
            current_index: 0,
        }
    }
    fn increment(&mut self) -> &mut Self {
        self.timeline.push(CompoundTween::new());
        self.current_index += 1;
        self
    }
    pub fn with(&mut self, tween: impl Into<BoxedTweenable>) -> &mut Self {
        self.timeline
            .get_mut(self.current_index)
            .expect("Current index should be within bounds of tween list")
            .push(tween.into());
        self
    }
    pub fn then(&mut self, tween: impl Into<BoxedTweenable>) -> &mut Self {
        self.increment().with(tween)
    }
}

impl Track for Timeline {
    fn spawn(self, commands: &mut Commands, entity: Entity) {
        todo!()
    }
}

pub struct CompoundTween {
    tweens: Vec<BoxedTweenable>,
}

impl CompoundTween {
    fn new() -> Self {
        Self { tweens: Vec::new() }
    }
    fn push(&mut self, tween: impl Into<BoxedTweenable>) -> &mut Self {
        self.tweens.push(tween.into());
        self
    }
    // fn append(&mut self, tweens: impl Iterator<Item = impl Into<BoxedTweenable>>) -> &mut Self {
    //     for t in tweens {
    //         self.tweens.push(t.into());
    //     }
    //     self
    // }
    fn longest_index(&self) -> Result<usize, TweenError> {
        if self.tweens.len() == 0 {
            return Err(TweenError::EmptyTween);
        }
        let mut current_longest_duration = TotalDuration::Infinite;
        let mut current_longest_index = 0;
        // get longest duration tween then return that tween's index
        for (i, tween) in self.tweens.iter().enumerate() {
            if let TotalDuration::Finite(l) = tween.total_duration()
                && (match current_longest_duration {
                    TotalDuration::Infinite => true,
                    TotalDuration::Finite(cl) if l > cl => true,
                    _ => false,
                })
            {
                current_longest_duration = tween.total_duration();
                current_longest_index = i;
            }
        }
        match current_longest_duration {
            TotalDuration::Infinite => Err(TweenError::OnlyInfinite),
            TotalDuration::Finite(_) => Ok(current_longest_index),
        }
    }
    // fn replace_with_sequence
}

// unused code, might eventually be used

// pub struct CompoundTween {
//     tweens: HashMap<TweenId, CompoundTween>,
//     id: TweenId,
// }
// impl CompoundTween {
//     pub fn new() -> Self {
//         Self { tweens: Vec::new() }
//     }
//     pub fn push(&mut self, tween: impl Into<BoxedTweenable>) -> &mut Self {
//         self.tweens.push(tween.into());
//         let bt = self.tweens[0];
//         self
//     }
//     pub fn append(&mut self, tweens: &mut Vec<BoxedTweenable>) -> &mut Self {
//         self.tweens.append(tweens.into());
//         self
//     }
// }

// enum Branch {
//     End(CompoundTween),
//     Branch(Box<Branch>),
// }
// Vec<(Sequence, _)>

// #[derive(Debug, Clone, Copy)]
// struct TweenId {
//     id: u32,
//     offset: u32,
// }
// impl TweenId {
//     pub fn new() -> Self {
//         Self { id: 0, offset: 0 }
//     }
//     pub fn with_id(tween_id: Self) -> Self {
//         Self {
//             id: tween_id.id,
//             offset: 0,
//         }
//     }
//     pub fn increment(&mut self) -> Self {
//         self.offset += 1;
//         Self {
//             id: self.id + self.offset,
//             offset: 0,
//         }
//     }
//     fn id(&self) -> Self {
//         self.clone()
//     }
// }
