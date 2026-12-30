use bevy::ecs::{component::Component, entity::Entity, system::Commands};
use bevy::prelude::*;
use bevy_tweening::{
    AnimTarget, BoxedTweenable, Delay, IntoBoxedTweenable, Sequence, TotalDuration, TweenAnim,
};
use thiserror::Error;

use crate::TweenBundle;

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

/// Allows any implemented struct to
/// add a tween bundle to `Commands`.
pub trait Track {
    fn spawn(self, commands: &mut Commands, entity: Entity);
}

impl<T> Track for T
where
    T: IntoBoxedTweenable,
{
    fn spawn(self, commands: &mut Commands, entity: Entity) {
        commands.spawn((
            TweenAnim::new(self),
            AnimTarget::component::<Nothing>(entity),
            TweenBundle,
        ));
    }
}

/// Sequence of `CompoundTween`s. Each `CompoundTween` runs
/// in parallel while the timeline itself runs in a sequence.
pub struct Timeline {
    timeline: Vec<CompoundTween>,
    current_index: usize,
}
impl Timeline {
    /// Create a new `Timeline`.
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
    /// Add a new tween to the current time layer. Chain to
    /// make multiple tweens run in parallel.
    pub fn with(&mut self, tween: impl Into<BoxedTweenable>) -> &mut Self {
        self.timeline
            .get_mut(self.current_index)
            .expect("Current index should be within bounds of tween list")
            .push(tween.into());
        self
    }
    /// Advance to the next time layer and put the specified tween
    /// there. To add more parallel tweens at this layer, use [`with`](Self::with).
    pub fn then(&mut self, tween: impl Into<BoxedTweenable>) -> &mut Self {
        if self.timeline[self.current_index].tweens.len() == 0 {
            warn!(
                "Method `then` ran on empty CompoundTween in Timeline. Before adding a new layer, ensure the current layer has at least one tween"
            )
        }
        self.increment().with(tween)
    }
}

impl Track for Timeline {
    fn spawn(mut self, commands: &mut Commands, entity: Entity) {
        // check if this timeline only has one element
        // zero elements cannot happen but the only compound tween
        // present can be empty, which is warned down below
        if self.timeline.len() == 1 {
            // just run the single compound tween
            self.timeline.remove(0).spawn(commands, entity);
            return;
        }

        // condense all of the tweens into 1 single compound tween
        // (self.timeline.len() - 2)..=0
        for i in (0..(self.timeline.len() - 1)).rev() {
            let forward = self.timeline.remove(i + 1);
            let current = self.timeline.get_mut(i).expect("i is within vec bounds");
            // merge the tween in front of this one to this one
            if let Err(e) = current.join(forward) {
                error!("Error occured in tween: {e}");
            };
        }
        // get the lowest level tween (should be the only one now)
        // and spawn it
        self.timeline.remove(0).spawn(commands, entity)
    }
}

/// Every tween in a `CompoundTween` runs in
/// parallel (but does not necessarily finish at the same time)
pub struct CompoundTween {
    tweens: Vec<BoxedTweenable>,
}

impl CompoundTween {
    /// Create a new `CompoundTween`.
    fn new() -> Self {
        Self { tweens: Vec::new() }
    }
    /// Push a new tween to this compound tween.
    fn push(&mut self, tween: impl Into<BoxedTweenable>) -> &mut Self {
        self.tweens.push(tween.into());
        self
    }
    fn append(&mut self, tweens: impl Iterator<Item = impl Into<BoxedTweenable>>) -> &mut Self {
        for t in tweens {
            self.tweens.push(t.into());
        }
        self
    }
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
    fn replace_with_sequences(
        &mut self,
        longest_index: usize,
        next: CompoundTween,
    ) -> Result<(), TweenError> {
        let longest_tween = self.tweens.remove(longest_index);
        // convert into many sequences (replace longest_tween with delays
        // to give impression of other tween beginning right after this one)
        let TotalDuration::Finite(duration) = longest_tween.total_duration() else {
            return Err(TweenError::OnlyInfinite);
        };
        let mut sequences = vec![];
        for t in next.tweens {
            let s = Sequence::new([Delay::new(duration).into(), t]);
            sequences.push(s);
        }
        // add the sequences to this object
        self.append(sequences.into_iter());
        // also add the original tween back
        self.push(longest_tween);
        Ok(())
    }
    fn join(&mut self, next: CompoundTween) -> Result<(), TweenError> {
        self.replace_with_sequences(self.longest_index()?, next)
    }
}

impl Track for CompoundTween {
    fn spawn(self, commands: &mut Commands, entity: Entity) {
        if self.tweens.len() == 0 {
            warn!("CompoundTween has 0 tweens; doing nothing");
            return;
        }

        for t in self.tweens {
            // make sure this tween actually does something
            // (prevents a dumb panic)
            if t.target_type_id().is_none() {
                continue;
            }
            t.spawn(commands, entity)
        }
    }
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
