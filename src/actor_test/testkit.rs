use crate::actor_test::effect::completed_effect::{CompletedEffect, CompletedEffectToActor, CompletedEffectToTestkit};
use crate::actor_test::effect::create_child_effect::{
    CreateChildEffectToActor, CreateChildEffectToTestkit, TypeErasedCreateChildEffect,
};
use crate::actor_test::effect::recv_effect::{RecvEffect, RecvEffectToActor, RecvEffectToTestkit};
use crate::actor_test::effect::{Effect, EffectPrivate};
use crate::actor_test::scoped::BoxTestActor;
use crate::prelude::CreateChildEffect;
use futures::channel::{mpsc, oneshot};
use futures::{FutureExt, StreamExt};
use std::fmt::{Debug, Formatter};
use std::future::poll_fn;
use std::task::{Context, Poll};

pub struct Testkit<M, Output> {
    state: TestkitState<M, Output>,
    closed: bool,
}

impl<M, Output> Testkit<M, Output> {
    pub fn is_closed(&self) -> bool {
        self.closed
    }
}

impl<M, Output> Debug for Testkit<M, Output> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Testkit")
            .field("closed", &self.closed)
            .finish_non_exhaustive()
    }
}

struct TestkitState<M, Output> {
    recv_effect_to_testkit_receiver: mpsc::Receiver<RecvEffectToTestkit<M>>,
    recv_effect_to_actor_sender: mpsc::Sender<RecvEffectToActor<M>>,
    create_child_effect_to_testkit_receiver: mpsc::Receiver<CreateChildEffectToTestkit>,
    create_child_effect_to_actor_sender: mpsc::Sender<CreateChildEffectToActor>,
    completed_effect_to_testkit_receiver: oneshot::Receiver<CompletedEffectToTestkit<Output>>,
    /// Wrapped in Option so that it can be taken.
    completed_effect_to_actor_sender: Option<oneshot::Sender<CompletedEffectToActor<Output>>>,
}

impl<M, Output> TestkitState<M, Output> {
    async fn next(&mut self) -> Option<EffectPrivate<M, Output>> {
        poll_fn(|cx| self.poll(cx)).await
    }

    fn poll(&mut self, cx: &mut Context<'_>) -> Poll<Option<EffectPrivate<M, Output>>> {
        match self.recv_effect_to_testkit_receiver.poll_next_unpin(cx) {
            Poll::Ready(None) => {
                // this kind of effect comes from within the actor's receiver:
                // therefore, this case implies that the receiver has been dropped.
            }
            Poll::Ready(Some(incoming)) => {
                let private = EffectPrivate::from(incoming);
                return Poll::Ready(Some(private));
            }
            Poll::Pending => {}
        };

        match self.create_child_effect_to_testkit_receiver.poll_next_unpin(cx) {
            Poll::Ready(None) => {
                // this kind of effect comes from within the actor's cell:
                // therefore, this case implies that the cell has been dropped.
            }
            Poll::Ready(Some(incoming)) => {
                let private = EffectPrivate::from(incoming);
                return Poll::Ready(Some(private));
            }
            Poll::Pending => {}
        }

        match self.completed_effect_to_testkit_receiver.poll_unpin(cx) {
            Poll::Ready(Ok(incoming)) => {
                let private = EffectPrivate::from(incoming);
                return Poll::Ready(Some(private));
            }
            Poll::Ready(Err(oneshot::Canceled)) => return Poll::Ready(None),
            Poll::Pending => {}
        }

        Poll::Pending
    }
}

impl<M, Output> Testkit<M, Output> {
    pub(crate) const fn new(
        recv_effect_to_testkit_receiver: mpsc::Receiver<RecvEffectToTestkit<M>>,
        recv_effect_to_actor_sender: mpsc::Sender<RecvEffectToActor<M>>,
        create_child_effect_to_testkit_receiver: mpsc::Receiver<CreateChildEffectToTestkit>,
        create_child_effect_to_actor_sender: mpsc::Sender<CreateChildEffectToActor>,
        completed_effect_to_testkit_receiver: oneshot::Receiver<CompletedEffectToTestkit<Output>>,
        completed_effect_to_actor_sender: oneshot::Sender<CompletedEffectToActor<Output>>,
    ) -> Self {
        Self {
            state: TestkitState {
                recv_effect_to_testkit_receiver,
                recv_effect_to_actor_sender,
                create_child_effect_to_testkit_receiver,
                create_child_effect_to_actor_sender,
                completed_effect_to_testkit_receiver,
                completed_effect_to_actor_sender: Some(completed_effect_to_actor_sender),
            },
            closed: false,
        }
    }

    /// Receives an effect from the actor under test and evaluates it with the provided closure.
    ///
    /// The closure can return a generic object, such as the [Testkit] of a child actor.
    ///
    /// # Panics
    /// If the testkit has already received the [CompletedEffect].
    #[must_use]
    pub async fn test_next_effect<T>(&mut self, handler: impl for<'a> AsyncFnOnce(Effect<'_, M, Output>) -> T) -> T
    where
        M: Send + 'static,
        Output: Send + 'static,
    {
        // fast path
        if self.closed {
            panic!("testkit is closed");
        }

        let mut effect_private = self.state.next().await.expect("testkit is closed");
        let effect = effect_private.to_effect();

        let t = handler(effect).await;

        match effect_private {
            EffectPrivate::Recv(inner) => {
                let effect = RecvEffectToActor::from(inner);
                if self.state.recv_effect_to_actor_sender.try_send(effect).is_err() {
                    // The receiver of the actor under test has been dropped.
                }
            }
            EffectPrivate::CreateChild(inner) => {
                let effect = CreateChildEffectToActor::from(inner);
                if self.state.create_child_effect_to_actor_sender.try_send(effect).is_err() {
                    // The cell of the actor under test has been dropped.
                }
            }
            EffectPrivate::Completed(inner) => {
                let effect = CompletedEffectToActor::from(inner);
                self.state
                    .completed_effect_to_actor_sender
                    .take()
                    .unwrap()
                    .send(effect)
                    .expect("could not send the completed effect back to scoped actor task");

                self.closed = true;
            }
        }

        t
    }

    /// Receives a [RecvEffect] from the actor under test and evaluates it with the provided closure.
    ///
    /// The closure can return a generic object.
    ///
    /// # Panics
    /// If the testkit has already received the [CompletedEffect] or the received effect is not the right type.
    ///
    /// # Example
    /// ```
    /// use actum::prelude::*;
    ///
    /// async fn root<C, R>(mut cell: C, mut receiver: R, mut me: ActorRef<u64>) -> (C, ())
    /// where
    ///     C: CreateChild,
    ///     R: ReceiveMessage<u64>,
    /// {
    ///     let m1 = receiver.recv().await.into_message().unwrap();
    ///     me.try_send(m1 * 2).unwrap();
    ///     let m2 = receiver.recv().await.into_message().unwrap();
    ///     (cell, ())
    /// }
    ///
    /// #[tokio::main]
    /// async fn main() {
    ///     let ActumWithTestkit { task, mut actor_ref, mut testkit } = actum_with_testkit(root);
    ///     let handle = tokio::spawn(task);
    ///
    ///     actor_ref.try_send(1).unwrap();
    ///
    ///     let _ = testkit
    ///         .expect_recv_effect(async |effect| {
    ///             let m = effect.recv.as_ref().into_message().unwrap();
    ///             assert_eq!(*m, 1);
    ///         })
    ///         .await;
    ///
    ///     let _ = testkit
    ///         .expect_recv_effect(async |effect| {
    ///             let m = effect.recv.as_ref().into_message().unwrap();
    ///             assert_eq!(*m, 2);
    ///         })
    ///         .await;
    ///
    ///     let _ = testkit.expect_completed_effect(async |_| {}).await;
    ///
    ///     handle.await.unwrap();
    /// }
    /// ```
    #[must_use]
    pub async fn expect_recv_effect<T>(&mut self, handler: impl for<'a> AsyncFnOnce(RecvEffect<'a, M>) -> T) -> T
    where
        M: Send + 'static,
        Output: Send + 'static,
    {
        self.test_next_effect(async |effect| {
            let effect = effect.into_recv().expect("unexpected effect");
            handler(effect).await
        })
        .await
    }

    /// Receives a [TypeErasedCreateChildEffect] from the actor under test and evaluates it with the provided closure.
    ///
    /// The closure can return a generic object, such as the [Testkit] of the child actor.
    ///
    /// # Panics
    /// If the testkit has already received the [CompletedEffect] or the received effect is not the right type.
    ///
    /// # Examples
    /// Test whether the actor called [create_child](crate::core::create_child::CreateChild::create_child).
    ///
    /// # Example
    /// ```
    /// use actum::prelude::*;
    ///
    /// async fn parent<C, R>(mut cell: C, _receiver: R, _me: ActorRef<u64>) -> (C, ())
    /// where
    ///     C: CreateChild,
    ///     R: ReceiveMessage<u64>,
    /// {
    ///     let child = cell.create_child(child).await;
    ///     let handle = tokio::spawn(child.task);
    ///     handle.await.unwrap();
    ///     (cell, ())
    /// }
    ///
    /// async fn child<C, R>(mut cell: C, _receiver: R, _me: ActorRef<u32>) -> (C, ())
    /// where
    ///     C: CreateChild,
    ///     R: ReceiveMessage<u32>,
    /// {
    ///     (cell, ())
    /// }
    ///
    /// #[tokio::main]
    /// async fn main() {
    ///     let ActumWithTestkit { task, mut actor_ref, testkit: mut parent_tk } = actum_with_testkit(parent);
    ///     let handle = tokio::spawn(task);
    ///
    ///     let mut child_tk = parent_tk.expect_create_child_effect::<u32, (), _>(async |mut effect| {
    ///         effect.testkit
    ///     }).await;
    ///
    ///     child_tk.expect_completed_effect(async |_| {}).await;
    ///     parent_tk.expect_completed_effect(async |_| {}).await;
    ///
    ///     handle.await.unwrap();
    /// }
    /// ```
    #[must_use]
    pub async fn expect_type_erased_create_child_effect<T>(
        &mut self,
        handler: impl for<'a> AsyncFnOnce(TypeErasedCreateChildEffect) -> T,
    ) -> T
    where
        M: Send + 'static,
        Output: Send + 'static,
    {
        self.test_next_effect(async |effect| {
            let effect = effect.into_create_child().expect("unexpected effect");
            handler(effect).await
        })
        .await
    }

    #[must_use]
    pub async fn expect_create_child_effect<M2, Output2, T>(
        &mut self,
        handler: impl for<'a> AsyncFnOnce(CreateChildEffect<M2, Output2>) -> T,
    ) -> T
    where
        M: Send + 'static,
        Output: Send + 'static,
        M2: 'static,
        Output2: 'static,
    {
        self.test_next_effect(async |effect| {
            let effect = effect.into_create_child().expect("unexpected effect");
            let typed_effect = effect.downcast_unwrap::<M2, Output2>();
            handler(typed_effect).await
        })
        .await
    }

    #[must_use]
    pub async fn expect_create_child_effect_and_inject<M2, Output2>(
        &mut self,
        actor: BoxTestActor<M2, Output2>,
    ) -> Testkit<M2, Output2>
    where
        M: Send + 'static,
        Output: Send + 'static,
        M2: Send + 'static,
        Output2: Send + 'static,
    {
        self.expect_create_child_effect(async |effect| {
            let child_tk = effect.inject_actor(actor);
            child_tk
        })
        .await
    }

    #[must_use]
    pub async fn expect_child_testkit<M2, Output2>(&mut self) -> Testkit<M2, Output2>
    where
        M: Send + 'static,
        Output: Send + 'static,
        M2: 'static,
        Output2: 'static,
    {
        self.expect_create_child_effect(async |effect| effect.testkit).await
    }

    /// Receives the [CompletedEffect] from the actor under test and evaluates it with the provided closure.
    ///
    /// The closure can return a generic object, such as the [Testkit] of the child actor.
    ///
    /// # Panics
    /// If the testkit has already received the [CompletedEffect] or the received effect is not the right type.
    ///
    /// # Example
    /// Test whether the actor returned.
    /// ```
    /// use actum::prelude::*;
    ///
    /// async fn parent<C, R>(mut cell: C, _receiver: R, _me: ActorRef<u64>) -> (C, &'static str)
    /// where
    ///     C: CreateChild,
    ///     R: ReceiveMessage<u64>
    /// {
    ///     (cell, "returned")
    /// }
    ///
    /// #[tokio::main]
    /// async fn main() {
    ///     let ActumWithTestkit { task, mut actor_ref, mut testkit } = actum_with_testkit(parent);
    ///     let handle = tokio::spawn(task);
    ///
    ///     testkit.expect_completed_effect(async |effect| {
    ///         assert_eq!(*effect.output, "returned");
    ///     }).await;
    ///
    ///     handle.await.unwrap();
    /// }
    /// ```
    #[must_use]
    pub async fn expect_completed_effect<T>(
        &mut self,
        handler: impl for<'a> AsyncFnOnce(CompletedEffect<'a, Output>) -> T,
    ) -> T
    where
        M: Send + 'static,
        Output: Send + 'static,
    {
        let t = self
            .test_next_effect(async |effect| {
                let variant = effect.into_completed().expect("unexpected effect");
                handler(variant).await
            })
            .await;
        self.closed = true;
        t
    }
}

#[cfg(test)]
mod tests {
    use crate::actor_test::actum_with_testkit::ActumWithTestkit;
    use crate::actor_test::actum_with_testkit::actum_with_testkit;

    #[tokio::test]
    async fn test_that_closed_becomes_true_after_the_completed_effect_is_received() {
        let ActumWithTestkit { task, mut testkit, .. } =
            actum_with_testkit::<(), _, _, u32>(|cell, _, _| async move { (cell, 42) });
        let handle = tokio::spawn(task);

        let _ = testkit
            .expect_completed_effect(async |effect| {
                assert_eq!(*effect.output, 42);
            })
            .await;

        assert!(testkit.is_closed());

        handle.await.unwrap();
    }
}
