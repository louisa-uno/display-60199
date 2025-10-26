use strum::{EnumIter, FromRepr, IntoStaticStr};

pub use strum::IntoEnumIterator;

pub const BRIGHTNESS_DEFAULT: u8 = 16;
pub const BRIGHTNESS_MIN: u8 = 6;
pub const BRIGHTNESS_MAX: u8 = 32;

pub const BLE_UUID_VISOR_SERIVCE: &str = "3dde6590-6f5f-4539-856c-e7a642ed6f25";
pub const BLE_UUID_BRIGHTNESS_CHARACTERISTIC: &str = "ce29c55e-46ae-425f-8019-4566291d9d27";
pub const BLE_UUID_DISPLAY_CHARACTERISTIC: &str = "46547e03-79d8-4cce-b828-96d8d78f7d48";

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
    SolverAngry,
    Angry,
    Question,
    Concerned,
    Eepy,
    W,
    Neocat,
    Neofox,
    UwU,
    OwO,
    Error,
    Dollcode44203,
    Carbo,
    Bright1, // not used in android app directly
    Bright2, // not used in android app directly
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, FromRepr, IntoStaticStr)]
#[repr(u8)]
#[strum(serialize_all = "snake_case")]
pub enum Animation {
    Awawawa,
    Wink,
    Bubblesort,
    Quicksort,
    Cyclon,
    BadApple,
    Boot,
    GeigerCounter,
    Spiral,
    Bright,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, FromRepr, IntoStaticStr)]
#[repr(u8)]
#[strum(serialize_all = "snake_case")]
pub enum TextDecoration {
    Standard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, FromRepr, IntoStaticStr)]
#[repr(u8)]
#[strum(serialize_all = "snake_case")]
pub enum ColorizerSelection {
    Green,
    Purple,
    Red,
    Rainbow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, FromRepr, IntoStaticStr)]
#[repr(u8)]
#[strum(serialize_all = "snake_case")]
pub enum AuraColor {
    Pride,

    White, // Anger
    Pink, // Humor
    Red, // Pleasure
    Orange, // Well-being
    Yellow, // Approachability
    Green, // Friendliness
    Cyan, // Modesty
    Blue, // Formality
    Purple, // Contrition
    Brown, // Displeasure

    Black, // Completely dark
    Rainbow,

    TransBlue,
    TransPink,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, EnumIter, FromRepr, IntoStaticStr)]
#[repr(u8)]
#[strum(serialize_all = "snake_case")]
pub enum BackgroundAnimation {
    Matrix,
    PrideFlags,
    SineWave,
}


#[derive(Debug, Clone)]
pub enum DisplayMessage {
    Expression(Expression),
    Animation(Animation),
    Text(TextDecoration, String),
    Color(ColorizerSelection),
    Aura(AuraColor),
    BackgroundAnimation(BackgroundAnimation),
}

impl DisplayMessage {
    pub fn serialize(&self) -> Vec<u8> {
        match &self {
            Self::Expression(expr) => vec![0, *expr as _],
            Self::Animation(anim) => vec![1, *anim as _],
            Self::Text(deco, text) => {
                let mut result = vec![2, *deco as _];
                result.extend(text.as_bytes());
                result
            },
            Self::Color(color) => vec![3, *color as _],
            Self::Aura(color) => vec![4, *color as _],
            Self::BackgroundAnimation(anim) => vec![5, *anim as _],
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
            Some(2) => {
                let decoration = data.get(1).and_then(|b| TextDecoration::from_repr(*b))?;
                let text = data.split_at_checked(2).and_then(|(_, b)| String::from_utf8(b.to_vec()).ok())?;
                Some(Self::Text(decoration, text))
            },
            Some(3) => data
                .get(1)
                .and_then(|b| ColorizerSelection::from_repr(*b))
                .map(Self::Color),
            Some(4) => data
                .get(1)
                .and_then(|b| AuraColor::from_repr(*b))
                .map(Self::Aura),
            Some(5) => data
                .get(1)
                .and_then(|b| BackgroundAnimation::from_repr(*b))
                .map(Self::BackgroundAnimation),
            Some(_) | None => None,
        }
    }
}
