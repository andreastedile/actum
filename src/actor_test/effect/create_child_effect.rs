use crate::actor_test::scoped::BoxTestActor;
use crate::actor_test::testkit::Testkit;
use std::any::Any;
use std::fmt::{Debug, Formatter};

pub(crate) struct CreateChildEffectPrivate {
    /// Wrapped in Option so that it can be taken.
    pub testkit: Option<Box<dyn Any + Send>>,
    /// Wrapped in Option so that it can be taken.
    pub injected: Option<Box<dyn Any + Send>>,
}

impl Debug for CreateChildEffectPrivate {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreateChildEffect")
            .field("testkit", &self.testkit)
            .field("injected", &self.injected)
            .finish()
    }
}

pub struct TypeErasedCreateChildEffect<'a> {
    pub testkit: Box<dyn Any + Send>,
    pub(crate) injected: &'a mut Option<Box<dyn Any + Send>>,
}

impl<'a> Debug for TypeErasedCreateChildEffect<'a> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TypeErasedCreateChildEffect")
            .field("testkit", &self.testkit)
            .field("injected", &self.injected)
            .finish()
    }
}

impl<'a> TypeErasedCreateChildEffect<'a> {
    pub fn downcast<M: 'static, Output: 'static>(mut self) -> Result<CreateChildEffect<'a, M, Output>, Self> {
        match self.testkit.downcast::<Testkit<M, Output>>() {
            Ok(testkit) => Ok(CreateChildEffect {
                testkit: *testkit,
                injected: &mut *self.injected,
            }),
            Err(testkit) => {
                self.testkit = testkit;
                Err(self)
            }
        }
    }

    pub fn downcast_unwrap<M: 'static, Output: 'static>(self) -> CreateChildEffect<'a, M, Output> {
        self.downcast().unwrap()
    }
}

pub struct CreateChildEffect<'a, M, Output> {
    pub testkit: Testkit<M, Output>,
    pub(crate) injected: &'a mut Option<Box<dyn Any + Send>>,
}

impl<'a, M, Output> Debug for CreateChildEffect<'a, M, Output> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreateChildEffect")
            .field("testkit", &self.testkit)
            .finish()
    }
}

impl<'a, M, Output> CreateChildEffect<'a, M, Output> {
    pub fn inject_actor(self, actor: BoxTestActor<M, Output>) -> Testkit<M, Output>
    where
        M: Send + 'static,
        Output: Send + 'static,
    {
        *self.injected = Some(Box::new(actor));
        self.testkit
    }
}

/// From the actor under test to the testkit.
pub(crate) struct CreateChildEffectToTestkit {
    pub testkit: Box<dyn Any + Send>,
}

impl Debug for CreateChildEffectToTestkit {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreateChildEffect")
            .field("testkit", &self.testkit)
            .finish()
    }
}

/// From the testkit to the actor under test.
pub(crate) struct CreateChildEffectToActor {
    pub injected: Option<Box<dyn std::any::Any + Send>>,
}

impl Debug for CreateChildEffectToActor {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreateChildEffect")
            .field("injected", &self.injected)
            .finish()
    }
}

impl From<CreateChildEffectPrivate> for CreateChildEffectToActor {
    fn from(effect: CreateChildEffectPrivate) -> Self {
        CreateChildEffectToActor {
            injected: effect.injected,
        }
    }
}
