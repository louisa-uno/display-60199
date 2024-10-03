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
