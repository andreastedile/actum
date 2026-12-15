use crate::core::actor_ref::ActorRef;

pub struct CreatedActor<M, Scoped> {
    /// The scoped task of the newly created actor.
    pub task: Scoped,
    /// Reference to the newly created actor that can be used to send messages to it.
    pub actor_ref: ActorRef<M>,
}

impl<M, Scoped> CreatedActor<M, Scoped> {
    pub(crate) const fn new(task: Scoped, actor_ref: ActorRef<M>) -> Self {
        Self { task, actor_ref }
    }
}
