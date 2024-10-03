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

#[derive(Debug, Clone)]
pub enum DisplayMessage {
    Expression(Expression),
    Awawawa,
}

impl DisplayMessage {
    pub fn serialize(&self) -> Vec<u8> {
        match &self {
            Self::Expression(expr) => vec![0, *expr as _],
            Self::Awawawa => vec![1],
        }
    }

    pub fn deserialize(data: &[u8]) -> Option<Self> {
        match data.get(0) {
            Some(0) => data
                .get(1)
                .and_then(|b| Expression::from_repr(*b))
                .map(Self::Expression),
            Some(1) => Some(Self::Awawawa),
            Some(_) | None => None,
        }
    }
}
