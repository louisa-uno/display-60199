use strum::{EnumIter, FromRepr, IntoStaticStr};

pub use strum::IntoEnumIterator;

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, FromRepr, IntoStaticStr)]
#[repr(u8)]
#[strum(serialize_all = "snake_case")]
pub enum Expression {
    EyesOpen,
    Happy,
    Wink,
    AngleEyes,
    Blush,
    Solver,
    Angry,
    Question,
    Eepy,
    W,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, FromRepr, IntoStaticStr)]
#[repr(u8)]
#[strum(serialize_all = "snake_case")]
pub enum Animation {
    Awawawa,
    Wink,
}

#[derive(Debug, Clone)]
pub enum DisplayMessage {
    Expression(Expression),
    Animation(Animation),
}

impl DisplayMessage {
    pub fn serialize(&self) -> Vec<u8> {
        match &self {
            Self::Expression(expr) => vec![0, *expr as _],
            Self::Animation(anim) => vec![1, *anim as _],
        }
    }

    pub fn deserialize(data: &[u8]) -> Option<Self> {
        match data.get(0) {
            Some(0) => data
                .get(1)
                .and_then(|b| Expression::from_repr(*b))
                .map(Self::Expression),
            Some(1) => data
                .get(1)
                .and_then(|b| Animation::from_repr(*b))
                .map(Self::Animation),
            Some(_) | None => None,
        }
    }
}
