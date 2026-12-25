//! The camera's three Custom slots, C1 to C3, over Bluetooth: the only way a
//! recipe gets into a GR IV other than by hand. The USB port has no command
//! for it.
//!
//! The services, characteristics and rules are those documented by the GR
//! Photo project (MIT) from Ricoh's app, the firmware and runs on hardware;
//! see NOTICE.md. This code has only ever talked to the camera in `fake`.

pub mod fake;
#[cfg(any(target_os = "macos", windows))]
pub mod radio;

use crate::recipe::{self, Look};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

pub(crate) const MODEL: u128 = 0x00002A24_0000_1000_8000_00805F9B34FB;
pub(crate) const FIRMWARE: u128 = 0x00002A26_0000_1000_8000_00805F9B34FB;
/// Readable only over an encrypted link, so asking for it is what starts
/// pairing on a Mac.
pub(crate) const SERIAL: u128 = 0x0D2FC4D5_5CB3_4CDE_B519_445E599957D8;
/// Where a computer leaves its name for the camera's list of paired devices.
pub(crate) const VISITOR: u128 = 0xFE3A32F8_A189_42DE_A391_BC81AE4DAA76;

pub(crate) const NAMES: [u128; 3] = [
    0x30ADB439_1BC0_4B8E_9C8B_2BD1892AD6B0,
    0xE799198F_CF3F_4650_9373_B15DDA1B618C,
    0xDF77DD09_0A48_44AA_9664_2116D03B6FD7,
];
pub(crate) const LOOKS: [u128; 3] = [
    0x3E0673E0_1C7B_4F97_8CA6_5C2C8BC56680,
    0x0936B04C_7269_4CEF_9F34_07217D40CC55,
    0xCD879E7A_AB9F_4C58_90ED_689BAE67EF8E,
];

/// The most a slot's name can hold.
const LONGEST_NAME: usize = 32;

/// How far connecting has come, for the person waiting.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "stage")]
pub enum Stage {
    Searching,
    Found {
        name: String,
    },
    /// `code` is there when this app has to ask whether it matches the one on
    /// the camera. A Mac asks for itself.
    Pairing {
        code: Option<String>,
    },
    Reading,
}

/// An open connection to a paired camera. Requests go one at a time, as the
/// camera expects.
pub trait Link: Send + Sync {
    fn read(&self, what: u128) -> Result<Vec<u8>, String>;
    fn write(&self, what: u128, value: &[u8]) -> Result<(), String>;
}

/// What connecting can be told while it runs.
#[derive(Default)]
pub struct Control {
    stop: AtomicBool,
    matches: Mutex<Option<bool>>,
    answered: Condvar,
}

impl Control {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.answer(false);
    }
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    /// Whether the code on the camera is the one shown here.
    pub fn answer(&self, yes: bool) {
        *self.matches.lock().unwrap() = Some(yes);
        self.answered.notify_all();
    }
    /// Waits for that answer; no answer in time is a no.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub(crate) fn ask(&self) -> bool {
        let waiting = self.matches.lock().unwrap();
        let (answer, _) =
            self.answered.wait_timeout_while(waiting, Duration::from_secs(60), |a| a.is_none()).unwrap();
        *answer == Some(true)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Slot {
    /// 1 to 3.
    pub number: usize,
    pub name: String,
    pub look: Option<Look>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Camera {
    pub model: String,
    pub firmware: String,
    pub slots: Vec<Slot>,
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim_matches(['\0', ' ']).to_string()
}

/// Whether `model` on `firmware` has slots a computer can write.
pub fn can_receive(model: &str, firmware: &str) -> Result<(), String> {
    if model.contains("Monochrome") {
        return Err(
            "The GR IV Monochrome has Image Controls of its own, which GR Desk does not know yet.".into()
        );
    }
    if model.contains("GR III") {
        return Err(
            "The GR III and IIIx have no way to receive a recipe. It can be set on the camera by hand."
                .into(),
        );
    }
    if !model.contains("GR IV") {
        return Err(format!("{model} is not a GR IV."));
    }
    // The HDF body came with a later firmware than the one that added this.
    let old = |f: &str| {
        let (major, minor) = f.split_once('.')?;
        Some((major.parse::<u32>().ok()?, minor.parse::<u32>().ok()?) < (1, 4))
    };
    if old(firmware) == Some(true) {
        return Err(format!("The camera has firmware {firmware}. Receiving recipes needs 1.04 or later."));
    }
    Ok(())
}

/// Reads what the camera is and what its slots hold.
pub fn look_at(link: &dyn Link) -> Result<Camera, String> {
    let model = text(&link.read(MODEL)?);
    let firmware = text(&link.read(FIRMWARE)?);
    can_receive(&model, &firmware)?;
    let slots = (1..=3).map(|n| read_slot(link, n)).collect::<Result<_, _>>()?;
    Ok(Camera { model, firmware, slots })
}

fn read_slot(link: &dyn Link, number: usize) -> Result<Slot, String> {
    let name = text(&link.read(NAMES[number - 1])?);
    let look = recipe::decode_blob(&link.read(LOOKS[number - 1])?).ok();
    Ok(Slot { number, name, look })
}

/// Puts a recipe into a slot, and reads it back to be sure.
pub fn write_slot(link: &dyn Link, number: usize, name: &str, look: &Look) -> Result<Slot, String> {
    if !(1..=3).contains(&number) {
        return Err("A GR IV has three Custom slots, 1 to 3.".into());
    }
    let bytes = recipe::encode_blob(look);
    // The camera applies the same rules. Better to hear it here.
    recipe::check_blob(&bytes).map_err(|why| format!("This recipe cannot be sent: it is {why}."))?;
    let name = slot_name(name, look);
    link.write(LOOKS[number - 1], &bytes)?;
    link.write(NAMES[number - 1], name.as_bytes())?;
    let slot = read_slot(link, number)?;
    if slot.look.as_ref() != Some(look) {
        return Err(format!(
            "C{number} does not hold what was sent. Look at Custom {number} on the camera before using it."
        ));
    }
    Ok(slot)
}

/// `name` in the letters the camera can show.
pub fn slot_name(name: &str, look: &Look) -> String {
    let plain: String = name
        .chars()
        .map(|c| match c {
            '’' | '‘' => '\'',
            '“' | '”' => '"',
            '–' | '—' => '-',
            c => c,
        })
        .filter(|c| c.is_ascii_alphanumeric() || " @#%:.,/+\\\"'`~^*=()<>[]!?&_-".contains(*c))
        .collect();
    let plain = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let short = plain.get(..LONGEST_NAME).unwrap_or(&plain).trim_end();
    if short.is_empty() {
        look.base.label().to_string()
    } else {
        short.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakeCamera;
    use super::*;
    use crate::recipe::{Base, Param};

    fn look() -> Look {
        Look::new(Base::NegativeFilm, [(Param::Saturation, 2), (Param::Grain, 1)].into_iter().collect())
    }

    #[test]
    fn a_recipe_goes_in_and_the_other_slots_stay() {
        let camera = FakeCamera::new();
        let before = look_at(&camera).unwrap();
        assert_eq!(before.model, "RICOH GR IV");
        assert_eq!(before.slots.len(), 3);
        let slot = write_slot(&camera, 2, "Harbour", &look()).unwrap();
        assert_eq!(slot, Slot { number: 2, name: "Harbour".into(), look: Some(look()) });
        let after = look_at(&camera).unwrap();
        assert_eq!(after.slots[1], slot);
        assert_eq!((&after.slots[0], &after.slots[2]), (&before.slots[0], &before.slots[2]));
        assert!(write_slot(&camera, 4, "Harbour", &look()).is_err());
    }

    #[test]
    fn a_camera_that_keeps_something_else_is_noticed() {
        let mut camera = FakeCamera::new();
        camera.forgets = true;
        let e = write_slot(&camera, 1, "Harbour", &look()).unwrap_err();
        assert!(e.contains("does not hold what was sent"), "{e}");
    }

    #[test]
    fn names_fit_the_camera() {
        assert_eq!(slot_name("  Night   Window ", &look()), "Night Window");
        assert_eq!(slot_name("Reggie’s “Color” Negative – 2", &look()), "Reggie's \"Color\" Negative - 2");
        assert_eq!(slot_name("雨", &look()), "Negative Film");
        assert_eq!(slot_name(&"long name ".repeat(9), &look()), "long name long name long name lo");
    }

    #[test]
    fn only_a_gr_iv_with_the_right_firmware() {
        for (model, firmware, ok) in [
            ("RICOH GR IV", "1.20", true),
            ("RICOH GR IV HDF", "1.11", true),
            ("RICOH GR IV", "1.03", false),
            ("RICOH GR IV Monochrome", "1.20", false),
            ("RICOH GR III", "2.20", false),
            ("RICOH GR IIIx", "1.70", false),
            ("PENTAX K-3 Mark III", "2.30", false),
        ] {
            assert_eq!(can_receive(model, firmware).is_ok(), ok, "{model} {firmware}");
        }
    }

    #[test]
    fn stopping_ends_the_wait_for_a_code() {
        let control = Control::default();
        control.stop();
        assert!(!control.ask());
        assert!(control.stopped());
        let control = Control::default();
        control.answer(true);
        assert!(control.ask());
    }
}
