use bevy::ecs::{component::Component, entity::Entity, system::Commands};
use bevy::prelude::*;
use bevy_tweening::{
    AnimTarget, BoxedTweenable, Delay, IntoBoxedTweenable, Sequence, TotalDuration, TweenAnim,
};
use thiserror::Error;

use crate::TweenBundle;

/// Policy for what to do when 2 `Timeline`s run on the same entity.
/// Currently, it does not matter if the timelines modify different fields;
/// they are still considered to overlap.
#[derive(Debug, Clone, Default)]
pub enum OverridePolicy {
    #[default]
    /// Allows every Timeline to run in parallel.
    /// Note that if any timeline modifies the same field,
    ///   
    AllowDuplicate,
    BlockNewest,
    ReplaceOldest,
}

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
    fn spawn(self, commands: &mut Commands, entity: Entity) -> Vec<Entity>;
}

impl<T> Track for T
where
    T: IntoBoxedTweenable,
{
    fn spawn(self, commands: &mut Commands, entity: Entity) -> Vec<Entity> {
        vec![
            commands
                .spawn((
                    TweenAnim::new(self),
                    AnimTarget::component::<Nothing>(entity),
                    TweenBundle,
                ))
                .id(),
        ]
    }
}

/// Sequence of `CompoundTween`s. Each `CompoundTween` runs
/// in parallel while the timeline itself runs in a sequence.
pub struct Timeline {
    timeline: Vec<CompoundTween>,
    current_index: usize,
    pub(crate) policy: OverridePolicy,
}
impl Timeline {
    /// Create a new `Timeline`.
    pub fn new() -> Timeline {
        Self {
            timeline: vec![CompoundTween::new()],
            current_index: 0,
            policy: Default::default(),
        }
    }
    fn increment(&mut self) -> &mut Self {
        self.timeline.push(CompoundTween::new());
        self.current_index += 1;
        self
    }
    /// Add a new tween to the current time layer. Chain to
    /// make multiple tweens run in parallel. Assumes the entity being acted upon
    /// is this current entity.
    pub fn with(&mut self, tween: impl Into<BoxedTweenable>) -> &mut Self {
        self.add(TweenTarget::This, tween.into())
    }
    /// Add a new tween to the current time layer. Chain to
    /// make multiple tweens run in parallel. Requires specifying the entity that this
    /// tween acts upon.
    pub fn with_on(&mut self, entity: Entity, tween: impl Into<BoxedTweenable>) -> &mut Self {
        self.add(TweenTarget::Entity(entity), tween.into())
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
    /// Advance to the next time layer and put the specified tween
    /// there. Requires specifying the entity that this tween acts upon.
    /// To add more parallel tweens at this layer, use [`with`](Self::with_on).
    pub fn then_on(&mut self, entity: Entity, tween: impl Into<BoxedTweenable>) -> &mut Self {
        if self.timeline[self.current_index].tweens.len() == 0 {
            warn!(
                "Method `then_on` ran on empty CompoundTween in Timeline. Before adding a new layer, ensure the current layer has at least one tween"
            )
        }
        self.increment().with_on(entity, tween)
    }
    fn add(&mut self, target: TweenTarget, tween: BoxedTweenable) -> &mut Self {
        self.timeline[self.current_index].push(EntityTween { target, tween });
        self
    }
    pub fn set_policy(&mut self, policy: OverridePolicy) -> &mut Self {
        self.policy = policy;
        self
    }
    pub fn play(self, commands: &mut Commands, entity: Entity) {
        commands.queue(move |world: &mut World| apply_policy(world, entity, self));
    }
}

#[derive(Component)]
struct Running(Vec<Entity>);

fn apply_policy(world: &mut World, owner: Entity, timeline: Timeline) {
    let mut running = world
        .get_mut::<Running>(owner)
        .map(|mut r| std::mem::take(&mut r.0))
        .unwrap_or_default();

    // keep animations that are actually running
    running.retain(|&e| world.get::<TweenAnim>(e).is_some());

    let blocked = matches!(timeline.policy, OverridePolicy::BlockNewest) && !running.is_empty();
    if !blocked {
        if matches!(timeline.policy, OverridePolicy::ReplaceOldest) {
            for e in running.drain(..) {
                world.despawn(e);
            }
        }
        running.extend(timeline.spawn(&mut world.commands(), owner));
        world.flush();
    }

    if let Ok(mut owner) = world.get_entity_mut(owner) {
        owner.insert(Running(running));
    }
}

impl Track for Timeline {
    fn spawn(mut self, commands: &mut Commands, entity: Entity) -> Vec<Entity> {
        // check if this timeline only has one element
        // zero elements cannot happen but the only compound tween
        // present can be empty, which is warned down below
        if self.timeline.len() == 1 {
            // just run the single compound tween
            return self.timeline.remove(0).spawn(commands, entity);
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

///
pub enum TweenTarget {
    This,
    Entity(Entity),
}
impl TweenTarget {
    pub fn resolve(self, this: Entity) -> Entity {
        match self {
            Self::This => this,
            Self::Entity(e) => e,
        }
    }
}

/// Contains a tween and the entity it is to target.
struct EntityTween {
    target: TweenTarget,
    tween: BoxedTweenable,
}

/// Every tween in a `CompoundTween` runs in
/// parallel (but does not necessarily finish at the same time)
pub struct CompoundTween {
    tweens: Vec<EntityTween>,
}

impl CompoundTween {
    /// Create a new `CompoundTween`.
    fn new() -> Self {
        Self { tweens: Vec::new() }
    }
    /// Push a new tween to this compound tween.
    fn push(&mut self, tween: EntityTween) -> &mut Self {
        self.tweens.push(tween);
        self
    }
    fn append(&mut self, tweens: impl Iterator<Item = EntityTween>) -> &mut Self {
        for t in tweens {
            self.tweens.push(t);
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
            if let TotalDuration::Finite(l) = tween.tween.total_duration()
                && (match current_longest_duration {
                    TotalDuration::Infinite => true,
                    TotalDuration::Finite(cl) if l > cl => true,
                    _ => false,
                })
            {
                current_longest_duration = tween.tween.total_duration();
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
        let TotalDuration::Finite(duration) = longest_tween.tween.total_duration() else {
            return Err(TweenError::OnlyInfinite);
        };
        let delays = next.tweens.into_iter().map(|t| EntityTween {
            target: t.target,
            tween: Sequence::new([Delay::new(duration).into(), t.tween]).into(),
        });
        // add the sequences to this object
        self.append(delays);
        // also add the original tween back
        self.push(longest_tween);
        Ok(())
    }
    fn join(&mut self, next: CompoundTween) -> Result<(), TweenError> {
        self.replace_with_sequences(self.longest_index()?, next)
    }
}

impl Track for CompoundTween {
    fn spawn(self, commands: &mut Commands, entity: Entity) -> Vec<Entity> {
        if self.tweens.len() == 0 {
            warn!("CompoundTween has 0 tweens; doing nothing");
            return Vec::<Entity>::new();
        }

        let mut entities = Vec::new();
        for t in self.tweens {
            // make sure this tween actually does something
            // (prevents a dumb panic)
            if t.tween.target_type_id().is_none() {
                continue;
            }
            let target = match t.target {
                TweenTarget::This => entity,
                TweenTarget::Entity(e) => e,
            };
            entities.extend(t.tween.spawn(commands, target))
        }
        entities
    }
}
