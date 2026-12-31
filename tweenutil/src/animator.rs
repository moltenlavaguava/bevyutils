use std::sync::Arc;

use bevy::{
    ecs::{lifecycle::HookContext, world::DeferredWorld},
    prelude::*,
};

use crate::timeline::Timeline;

type Installer = Arc<dyn Fn(&mut World, Entity) -> [Entity; 2] + Send + Sync>;

#[derive(Component, Default, Clone)]
#[component(on_add = install, on_remove = uninstall)]
pub struct Animator {
    installers: Vec<Installer>,
}

#[derive(Component)]
struct Installed(Vec<Entity>);

impl Animator {
    pub fn new<E, M, S>(system: S) -> Self
    where
        E: EntityEvent + Clone,
        M: 'static,
        S: IntoSystem<In<E>, Timeline, M> + Clone + Send + Sync + 'static,
    {
        Self::default().and(system)
    }
    pub fn and<E, M, S>(mut self, system: S) -> Self
    where
        E: EntityEvent + Clone,
        M: 'static,
        S: IntoSystem<In<E>, Timeline, M> + Clone + Send + Sync + 'static,
    {
        self.installers
            .push(Arc::new(move |world: &mut World, entity: Entity| {
                let id = world.register_system(system.clone());
                let observer = Observer::new(move |event: On<E>, mut commands: Commands| {
                    let entity = event.event_target();
                    let data = (*event).clone();
                    commands.queue(move |world: &mut World| {
                        match world.run_system_with(id, data) {
                            Ok(t) => t.play(&mut world.commands(), entity),
                            Err(e) => error!("failed to build timeline: {e}"),
                        }
                    });
                })
                .with_entity(entity);
                [world.spawn(observer).id(), id.entity()]
            }));
        self
    }
}

fn install(mut world: DeferredWorld, context: HookContext) {
    let entity = context.entity;
    let Some(animator) = world.get::<Animator>(entity) else {
        return;
    };
    let installers = animator.installers.clone();

    world.commands().queue(move |world: &mut World| {
        if world.get_entity(entity).is_err() {
            return;
        }
        let created = installers.iter().flat_map(|f| f(world, entity)).collect();
        world.entity_mut(entity).insert(Installed(created));
    });
}

fn uninstall(mut world: DeferredWorld, context: HookContext) {
    let Some(installed) = world.get::<Installed>(context.entity) else {
        return;
    };
    let created = installed.0.clone();

    let mut commands = world.commands();
    for entity in created {
        commands.entity(entity).try_despawn();
    }
}
