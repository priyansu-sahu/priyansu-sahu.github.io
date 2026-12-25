//! Recipes: what an Image Control look is, how the camera stores one, and how
//! people write one down.

mod blob;
mod schema;
mod text;

pub use blob::{check as check_blob, decode as decode_blob, encode as encode_blob, BLOB_LENGTH};
pub use schema::{schema, Base, Param, Values, BASES};
pub use text::{format as to_text, parse as parse_text, Parsed};

use serde::{Deserialize, Serialize};

/// An Image Control look: a base and the adjustments that base has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Loose")]
pub struct Look {
    pub base: Base,
    pub values: Values,
}

/// A look as it arrives from a file or the interface, before it is known to
/// be complete.
#[derive(Deserialize)]
struct Loose {
    base: Base,
    #[serde(default)]
    values: Values,
}

impl From<Loose> for Look {
    fn from(l: Loose) -> Look {
        Look::new(l.base, l.values)
    }
}

impl Look {
    /// `base` as the camera ships it.
    pub fn factory(base: Base) -> Look {
        Look::new(base, Values::new())
    }

    /// A look on `base`: exactly the parameters it has, each at the value
    /// given if the camera takes that value there, and at its factory value
    /// if not. The camera refuses a look that has one too few or too many.
    pub fn new(base: Base, given: Values) -> Look {
        let values = base
            .params()
            .iter()
            .map(|p| {
                let factory = base.factory(*p);
                let value = given.get(p).copied().filter(|v| p.accepts(*v)).unwrap_or(factory);
                (*p, value)
            })
            .collect();
        Look { base, values }
    }

    pub fn get(&self, p: Param) -> Option<i16> {
        self.values.get(&p).copied()
    }
}

/// What a recipe asks for that an Image Control slot cannot hold. The camera
/// keeps these in its ordinary menus, so they are set there by hand.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Beside {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub white_balance: Option<String>,
    /// Steps toward amber (positive) or blue (negative).
    #[serde(skip_serializing_if = "is_zero")]
    pub shift_amber: i8,
    /// Steps toward green (positive) or magenta (negative).
    #[serde(skip_serializing_if = "is_zero")]
    pub shift_green: i8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlight_correction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shadow_correction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noise_reduction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub iso: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure: Option<String>,
}

fn is_zero(n: &i8) -> bool {
    *n == 0
}

impl Beside {
    /// The white balance shift the way the camera shows it: `A2`, `G1A2`.
    pub fn shift(&self) -> Option<String> {
        let mut out = String::new();
        let mut put = |n: i8, plus: char, minus: char| {
            if n != 0 {
                out.push(if n > 0 { plus } else { minus });
                out.push_str(&n.unsigned_abs().to_string());
            }
        };
        put(self.shift_green, 'G', 'M');
        put(self.shift_amber, 'A', 'B');
        (!out.is_empty()).then_some(out)
    }

    pub fn is_empty(&self) -> bool {
        *self == Beside::default()
    }
}
