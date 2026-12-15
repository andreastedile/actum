use std::future::Future;

/// The future of an actor running in a cell of type `C`.
///
/// An actor's future resolves to a pair made of the cell it was given and the actor's output.
/// This trait makes the output available as the [associated type](Self::Out) `Out`, so that types
/// and traits dealing with actor futures do not need to carry the output as an additional generic
/// parameter.
///
/// # Why this matters
///
/// If the output were a free generic parameter of, for instance,
/// [CreateChild::ScopedActorTaskT](crate::core::create_child::CreateChild::ScopedActorTaskT),
/// it would end up in the coroutine of any generic actor which creates a child.
/// The compiler generalizes the lifetimes occurring in the types stored in a coroutine, which
/// turns an output such as `&'static str` into `&'a str` for any `'a` and makes the where clauses
/// of those types unprovable, resulting in errors such as
/// "implementation of `Send` is not general enough".
/// Expressing the output as a projection of the actor's future avoids this entirely.
pub trait ActorFuture<C>: Future<Output = (C, <Self as ActorFuture<C>>::Out)> {
    /// The output of the actor.
    type Out;
}

impl<C, Output, Fut> ActorFuture<C> for Fut
where
    Fut: Future<Output = (C, Output)>,
{
    type Out = Output;
}
