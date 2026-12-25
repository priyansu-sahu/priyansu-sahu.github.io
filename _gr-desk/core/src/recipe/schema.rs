//! The GR IV's Image Controls: which parameters each one has, the values the
//! camera takes for them, and the values it ships with.
//!
//! Sources, for anyone checking: the parameter lists, ids and ranges are those
//! the camera's own firmware 1.20 enforces on a Custom slot, as documented by
//! the GR Photo project (MIT); see NOTICE.md and docs/what-the-camera-allows.md.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub type Values = BTreeMap<Param, i16>;

/// A base image, in the order the camera's menu lists them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Base {
    Standard,
    Vivid,
    Monotone,
    SoftMonotone,
    HardMonotone,
    HiContrastBw,
    NegativeFilm,
    PositiveFilm,
    CinemaYellow,
    CinemaGreen,
    CrossProcessing,
    BleachBypass,
    Retro,
    HdrTone,
}

use Base::*;

pub const BASES: [Base; 14] = [
    Standard,
    Vivid,
    Monotone,
    SoftMonotone,
    HardMonotone,
    HiContrastBw,
    NegativeFilm,
    PositiveFilm,
    CinemaYellow,
    CinemaGreen,
    CrossProcessing,
    BleachBypass,
    Retro,
    HdrTone,
];

/// Something a base lets you adjust. The order is the camera's: a Custom slot
/// lists its parameters by rising id, and is refused in any other order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Param {
    Saturation,
    Hue,
    Key,
    Contrast,
    Highlight,
    Shadow,
    Sharpness,
    ToningMono,
    ToningCinema,
    ToningBleach,
    ToningRetro,
    ToningHdr,
    Filter,
    FilterRed,
    FilterGreen,
    FilterBlue,
    Shading,
    Clarity,
    Grain,
    GrainSize,
    GrainStrength,
    HdrLevel,
    ColorTone,
}

use Param::*;

/// How a parameter's values read.
pub enum Scale {
    /// −4 to +4.
    Steps,
    /// A percentage, −200 to +200.
    Percent,
    /// Named choices, the first of them for the value given.
    Choices(i16, &'static [&'static str]),
}

impl Param {
    pub fn scale(self) -> Scale {
        use Scale::*;
        match self {
            Saturation | Hue | Key | Contrast | Highlight | Shadow | Sharpness | ToningRetro | Shading
            | Clarity => Steps,
            FilterRed | FilterGreen | FilterBlue => Percent,
            ToningMono => Choices(0, &["Off", "Sepia", "Red", "Green", "Blue", "Purple"]),
            ToningCinema | GrainStrength => Choices(0, &["Low", "Medium", "High"]),
            ToningBleach => Choices(0, &["Off", "Normal", "Cool", "Warm"]),
            ToningHdr => Choices(0, &["Off", "Black & White", "Sepia"]),
            Filter | Grain => Choices(0, &["Off", "On"]),
            GrainSize => Choices(0, &["Small", "Medium", "Large"]),
            HdrLevel => Choices(0, &["Off", "Low", "Medium", "High"]),
            ColorTone => Choices(0, &["Basic", "Magenta", "Yellow"]),
        }
    }

    pub fn range(self) -> (i16, i16) {
        match self.scale() {
            Scale::Steps => (-4, 4),
            Scale::Percent => (-200, 200),
            Scale::Choices(first, names) => (first, first + names.len() as i16 - 1),
        }
    }

    pub fn accepts(self, value: i16) -> bool {
        let (low, high) = self.range();
        (low..=high).contains(&value)
    }

    /// The name in the camera's menu.
    pub fn label(self) -> &'static str {
        match self {
            Saturation => "Saturation",
            Hue => "Hue",
            Key => "High/Low Key",
            Contrast => "Contrast",
            Highlight => "Contrast (Highlight)",
            Shadow => "Contrast (Shadow)",
            Sharpness => "Sharpness",
            ToningMono | ToningCinema | ToningBleach | ToningRetro | ToningHdr => "Toning",
            Filter => "Filter Effect",
            FilterRed => "Filter Red",
            FilterGreen => "Filter Green",
            FilterBlue => "Filter Blue",
            Shading => "Shading",
            Clarity => "Clarity",
            Grain => "Grain Effect",
            GrainSize => "Grain Size",
            GrainStrength => "Grain Intensity",
            HdrLevel => "HDR Tone Level",
            ColorTone => "Color Tone",
        }
    }

    /// The parameter that has to be on for this one to do anything.
    pub fn depends_on(self) -> Option<Param> {
        match self {
            FilterRed | FilterGreen | FilterBlue => Some(Filter),
            GrainSize | GrainStrength => Some(Grain),
            _ => None,
        }
    }

    /// The value's name as the camera shows it.
    pub fn show(self, value: i16) -> String {
        match self.scale() {
            Scale::Choices(first, names) => {
                names.get((value - first) as usize).map_or_else(|| value.to_string(), |n| n.to_string())
            }
            Scale::Percent => format!("{value:+}%"),
            Scale::Steps if value == 0 => "0".into(),
            Scale::Steps => format!("{value:+}"),
        }
    }
}

const COLOR: [Param; 7] = [Saturation, Hue, Key, Contrast, Highlight, Shadow, Sharpness];

impl Base {
    pub fn label(self) -> &'static str {
        match self {
            Standard => "Standard",
            Vivid => "Vivid",
            Monotone => "Monotone",
            SoftMonotone => "Soft Monotone",
            HardMonotone => "Hard Monotone",
            HiContrastBw => "Hi-Contrast B&W",
            NegativeFilm => "Negative Film",
            PositiveFilm => "Positive Film",
            CinemaYellow => "Cinema (Yellow)",
            CinemaGreen => "Cinema (Green)",
            CrossProcessing => "Cross Processing",
            BleachBypass => "Bleach Bypass",
            Retro => "Retro",
            HdrTone => "HDR Tone",
        }
    }

    /// The number a Custom slot holds for this base. 10 to 12 are the slots
    /// themselves, which is why Negative Film starts at 13.
    pub fn code(self) -> u8 {
        match self {
            Standard => 0,
            Vivid => 1,
            Monotone => 2,
            SoftMonotone => 3,
            HardMonotone => 4,
            HiContrastBw => 5,
            PositiveFilm => 6,
            BleachBypass => 7,
            Retro => 8,
            HdrTone => 9,
            NegativeFilm => 13,
            CinemaYellow => 14,
            CinemaGreen => 15,
            CrossProcessing => 16,
        }
    }

    pub fn from_code(code: u8) -> Option<Base> {
        BASES.into_iter().find(|b| b.code() == code)
    }

    pub fn is_monochrome(self) -> bool {
        matches!(self, Monotone | SoftMonotone | HardMonotone | HiContrastBw)
    }

    /// The parameters this base has, in the camera's order.
    pub fn params(self) -> Vec<Param> {
        let mut out: Vec<Param> = match self {
            HdrTone => return vec![Saturation, Hue, ToningHdr, HdrLevel],
            _ if self.is_monochrome() => COLOR[2..].to_vec(),
            _ => COLOR.to_vec(),
        };
        out.extend(match self {
            Monotone | SoftMonotone | HardMonotone | HiContrastBw => Some(ToningMono),
            CinemaYellow | CinemaGreen => Some(ToningCinema),
            BleachBypass => Some(ToningBleach),
            Retro => Some(ToningRetro),
            _ => None,
        });
        if matches!(self, Monotone | SoftMonotone | HiContrastBw) {
            out.extend([Filter, FilterRed, FilterGreen, FilterBlue]);
        }
        out.push(Shading);
        if self != SoftMonotone {
            out.push(Clarity);
        }
        if self.is_monochrome() || matches!(self, PositiveFilm | NegativeFilm | CinemaYellow | CinemaGreen) {
            out.extend([Grain, GrainSize, GrainStrength]);
        }
        if self == CrossProcessing {
            out.push(ColorTone);
        }
        out
    }

    /// What the camera ships this base with.
    pub fn factory(self, p: Param) -> i16 {
        // Saturation, hue, key, contrast, highlight, shadow, sharpness, shading.
        let steps: [i16; 8] = match self {
            Vivid => [0, 0, 0, 1, 0, 0, 1, 0],
            SoftMonotone => [0, 0, 1, -2, 0, 0, -1, 0],
            HardMonotone => [0, 0, -1, 2, 0, -2, 1, 0],
            HiContrastBw => [0, 0, 0, 0, 0, 0, 1, 0],
            PositiveFilm => [0, 0, -1, 3, -1, -2, 0, 0],
            NegativeFilm => [0, 0, 1, 1, 0, -1, 0, 0],
            CinemaYellow => [0, 0, -1, 3, 0, -2, -3, 0],
            CinemaGreen => [-2, 0, 0, 1, 0, -3, -3, 0],
            BleachBypass => [0, 0, 4, 4, 4, 0, 0, 0],
            Retro => [0, 0, 2, -3, 0, 0, -3, -3],
            HdrTone => [2, 0, 0, 0, 0, 0, 0, 0],
            Standard | Monotone | CrossProcessing => [0; 8],
        };
        match p {
            Saturation => steps[0],
            Hue => steps[1],
            Key => steps[2],
            Contrast => steps[3],
            Highlight => steps[4],
            Shadow => steps[5],
            Sharpness => steps[6],
            Shading => steps[7],
            Grain => (self == HiContrastBw) as i16,
            GrainStrength if self == HiContrastBw => 2,
            GrainSize | GrainStrength | ToningCinema | ToningBleach | ToningRetro => 1,
            HdrLevel => 2,
            // The first of the camera's four filter presets, for when the
            // filter is switched on.
            FilterRed => 10,
            FilterGreen => 70,
            FilterBlue => 20,
            Clarity | ToningMono | ToningHdr | Filter | ColorTone => 0,
        }
    }
}

/// All of the above for the interface, so that it holds no copy of its own.
pub fn schema() -> Value {
    let params: serde_json::Map<String, Value> = BASES
        .iter()
        .flat_map(|b| b.params())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(|p| {
            let (low, high) = p.range();
            let (kind, choices) = match p.scale() {
                Scale::Steps => ("steps", None),
                Scale::Percent => ("percent", None),
                Scale::Choices(_, names) => ("choice", Some(names)),
            };
            let about = json!({
                "label": p.label(), "kind": kind, "min": low, "max": high,
                "choices": choices, "dependsOn": p.depends_on(),
            });
            (key(p), about)
        })
        .collect();
    let bases: Vec<Value> = BASES
        .iter()
        .map(|b| {
            let factory = super::Look::factory(*b).values;
            json!({
                "id": b, "label": b.label(), "mono": b.is_monochrome(),
                "params": b.params(), "factory": factory,
            })
        })
        .collect();
    json!({ "bases": bases, "params": params })
}

fn key(p: Param) -> String {
    json!(p).as_str().expect("a parameter is written as its name").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::Look;

    #[test]
    fn every_factory_value_is_one_the_camera_takes() {
        for b in BASES {
            for p in b.params() {
                assert!(p.accepts(b.factory(p)), "{} {:?}", b.label(), p);
            }
        }
    }

    #[test]
    fn parameters_come_in_the_cameras_order() {
        for b in BASES {
            let params = b.params();
            assert!(params.windows(2).all(|w| w[0] < w[1]), "{}", b.label());
        }
    }

    #[test]
    fn codes_are_distinct_and_read_back() {
        for b in BASES {
            assert_eq!(Base::from_code(b.code()), Some(b));
        }
        assert_eq!(Base::from_code(10), None, "a slot is not a base");
    }

    #[test]
    fn a_look_always_has_exactly_its_bases_parameters() {
        let mut given = Values::new();
        given.insert(Saturation, 3);
        given.insert(Grain, 1); // Standard has no grain
        given.insert(Contrast, 9); // out of range
        let look = Look::new(Standard, given);
        assert_eq!(look.values.keys().copied().collect::<Vec<_>>(), Standard.params());
        assert_eq!(look.get(Saturation), Some(3));
        assert_eq!(look.get(Grain), None);
        assert_eq!(look.get(Contrast), Some(0));
    }

    #[test]
    fn values_read_as_the_camera_shows_them() {
        assert_eq!(Saturation.show(2), "+2");
        assert_eq!(Saturation.show(0), "0");
        assert_eq!(Saturation.show(-4), "-4");
        assert_eq!(ToningMono.show(1), "Sepia");
        assert_eq!(GrainStrength.show(2), "High");
    }

    #[test]
    fn the_schema_names_every_parameter_a_base_uses() {
        let s = schema();
        for b in s["bases"].as_array().unwrap() {
            for p in b["params"].as_array().unwrap() {
                assert!(s["params"][p.as_str().unwrap()]["label"].is_string());
            }
        }
        assert_eq!(s["bases"][7]["id"], "positive-film");
        assert_eq!(s["bases"][7]["factory"]["contrast"], 3);
    }
}
