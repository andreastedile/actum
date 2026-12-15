pub mod completed_effect;
pub mod create_child_effect;
pub mod recv_effect;

use crate::actor_test::effect::completed_effect::{CompletedEffect, CompletedEffectPrivate, CompletedEffectToTestkit};
use crate::actor_test::effect::create_child_effect::{
    CreateChildEffectPrivate, CreateChildEffectToTestkit, TypeErasedCreateChildEffect,
};
use crate::actor_test::effect::recv_effect::{RecvEffect, RecvEffectPrivate, RecvEffectToTestkit};
use enum_as_inner::EnumAsInner;
use std::fmt::{Debug, Formatter};

#[derive(EnumAsInner)]
pub enum Effect<'a, M, Output> {
    Recv(RecvEffect<'a, M>),
    CreateChild(TypeErasedCreateChildEffect<'a>),
    Completed(CompletedEffect<'a, Output>),
}

impl<'a, M, Output> Debug for Effect<'a, M, Output> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Recv(inner) => inner.fmt(f),
            Self::CreateChild(inner) => inner.fmt(f),
            Self::Completed(inner) => inner.fmt(f),
        }
    }
}

pub(crate) enum EffectPrivate<M, Output> {
    Recv(RecvEffectPrivate<M>),
    CreateChild(CreateChildEffectPrivate),
    Completed(CompletedEffectPrivate<Output>),
}

impl<M, Output> EffectPrivate<M, Output> {
    #[allow(clippy::wrong_self_convention)]
    pub fn to_effect(&mut self) -> Effect<'_, M, Output> {
        match self {
            EffectPrivate::Recv(variant) => {
                //
                Effect::Recv(RecvEffect {
                    recv: &mut variant.recv,
                    discarded: &mut variant.discarded,
                })
            }
            EffectPrivate::CreateChild(variant) => {
                //
                Effect::CreateChild(TypeErasedCreateChildEffect {
                    testkit: variant.testkit.take().unwrap(),
                    injected: &mut variant.injected,
                })
            }
            EffectPrivate::Completed(variant) => {
                //
                Effect::Completed(CompletedEffect {
                    output: &mut variant.output,
                })
            }
        }
    }
}

impl<M, Output> From<RecvEffectToTestkit<M>> for EffectPrivate<M, Output> {
    fn from(effect: RecvEffectToTestkit<M>) -> Self {
        Self::Recv(RecvEffectPrivate {
            recv: effect.recv,
            discarded: false,
        })
    }
}

impl<M, Output> From<CreateChildEffectToTestkit> for EffectPrivate<M, Output> {
    fn from(effect: CreateChildEffectToTestkit) -> Self {
        Self::CreateChild(CreateChildEffectPrivate {
            testkit: Some(effect.testkit),
            injected: None,
        })
    }
}

impl<M, Output> From<CompletedEffectToTestkit<Output>> for EffectPrivate<M, Output> {
    fn from(effect: CompletedEffectToTestkit<Output>) -> Self {
        Self::Completed(CompletedEffectPrivate { output: effect.output })
    }
}
