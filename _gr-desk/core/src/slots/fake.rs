//! A camera made of memory, for the demo and the tests. It refuses what a GR
//! IV refuses: anything but 56 bytes, a base it does not have, settings that
//! are missing, out of order or out of range.

use super::{Control, Link, Stage, FIRMWARE, LOOKS, MODEL, NAMES, SERIAL, VISITOR};
use crate::recipe::{check_blob, encode_blob, Base, Look, Param};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

pub struct FakeCamera {
    values: Mutex<HashMap<u128, Vec<u8>>>,
    /// Accepts a recipe and keeps the old one.
    pub forgets: bool,
}

impl Default for FakeCamera {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeCamera {
    pub fn new() -> FakeCamera {
        // The camera pads its texts with zeros.
        let padded = |s: &str, to: usize| {
            let mut b = s.as_bytes().to_vec();
            b.resize(to, 0);
            b
        };
        let mut values = HashMap::from([
            (MODEL, padded("RICOH GR IV", 32)),
            (FIRMWARE, padded("1.21", 16)),
            (SERIAL, padded("0000000", 16)),
        ]);
        let evening = Look::new(
            Base::PositiveFilm,
            [(Param::Saturation, 1), (Param::Clarity, 1), (Param::Shading, -1)].into_iter().collect(),
        );
        let slots = [
            ("Evening walk", evening),
            ("CUSTOM2", Look::factory(Base::Standard)),
            ("CUSTOM3", Look::factory(Base::Monotone)),
        ];
        for (n, (name, look)) in slots.iter().enumerate() {
            values.insert(NAMES[n], padded(name, 32));
            values.insert(LOOKS[n], encode_blob(look).to_vec());
        }
        FakeCamera { values: Mutex::new(values), forgets: false }
    }
}

impl Link for FakeCamera {
    fn read(&self, what: u128) -> Result<Vec<u8>, String> {
        self.values.lock().unwrap().get(&what).cloned().ok_or_else(|| "The camera has no such thing.".into())
    }

    fn write(&self, what: u128, value: &[u8]) -> Result<(), String> {
        if LOOKS.contains(&what) {
            check_blob(value).map_err(|why| format!("The camera refused it: {why}."))?;
            if self.forgets {
                return Ok(());
            }
        } else if NAMES.contains(&what) {
            if value.len() > 32 {
                return Err("The camera refused the name.".into());
            }
        } else if what != VISITOR {
            return Err("The camera does not let that be changed.".into());
        }
        self.values.lock().unwrap().insert(what, value.to_vec());
        Ok(())
    }
}

/// Goes through the motions of finding and pairing with the fake camera.
pub fn connect(tell: &dyn Fn(Stage), control: &Control) -> Result<Box<dyn Link>, String> {
    let steps = [
        (Stage::Searching, 700),
        (Stage::Found { name: "GR_0000000".into() }, 500),
        (Stage::Pairing { code: None }, 1100),
        (Stage::Reading, 400),
    ];
    for (stage, wait) in steps {
        if control.stopped() {
            return Err(String::new());
        }
        tell(stage);
        std::thread::sleep(Duration::from_millis(wait));
    }
    Ok(Box::new(FakeCamera::new()))
}
