//! Recipes as people write them: reading one pasted from a blog, a caption or
//! a chat, and writing one that reads back the same.

use super::schema::{Base, Param, Scale, Values, BASES};
use super::{Beside, Look};
use serde::Serialize;

#[derive(Debug, Default, Serialize)]
pub struct Parsed {
    pub name: Option<String>,
    pub look: Option<Look>,
    pub beside: Beside,
    /// Settings the text gave. The rest of `look` is the base's own values.
    pub given: Vec<Param>,
    /// Things in the text that look like settings and could not be used.
    pub problems: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Key {
    Base,
    Step(Param),
    /// Toning means something different on each base, so it waits for one.
    Toning,
    Filter,
    Grain,
    GrainSize,
    GrainStrength,
    WhiteBalance,
    Shift,
    HighlightCorrection,
    ShadowCorrection,
    NoiseReduction,
    Iso,
    Exposure,
    /// Known, and nothing to do with a look; named so that its value is not
    /// read as someone else's.
    Other,
}

/// Every way of writing each setting that is worth knowing. Longer names win,
/// so "highlight correction" is never read as "highlight".
const NAMES: &[(&str, Key)] = &[
    ("image control effect", Key::Base),
    ("image control", Key::Base),
    ("image tone", Key::Base),
    ("base image", Key::Base),
    ("base look", Key::Base),
    ("film simulation", Key::Base),
    ("base", Key::Base),
    ("effect", Key::Base),
    ("saturation", Key::Step(Param::Saturation)),
    ("sat", Key::Step(Param::Saturation)),
    ("hue", Key::Step(Param::Hue)),
    ("high/low key adjustment", Key::Step(Param::Key)),
    ("high/low key adj", Key::Step(Param::Key)),
    ("high/low key", Key::Step(Param::Key)),
    ("high low key", Key::Step(Param::Key)),
    ("high-low key", Key::Step(Param::Key)),
    ("high & low key", Key::Step(Param::Key)),
    ("hi/low key", Key::Step(Param::Key)),
    ("hi/lo key", Key::Step(Param::Key)),
    ("highlow key", Key::Step(Param::Key)),
    ("high/low", Key::Step(Param::Key)),
    ("key", Key::Step(Param::Key)),
    ("contrast (highlights)", Key::Step(Param::Highlight)),
    ("contrast (highlight)", Key::Step(Param::Highlight)),
    ("contrast(highlight)", Key::Step(Param::Highlight)),
    ("contrast - highlight", Key::Step(Param::Highlight)),
    ("contrast highlights", Key::Step(Param::Highlight)),
    ("contrast highlight", Key::Step(Param::Highlight)),
    ("contrast (high)", Key::Step(Param::Highlight)),
    ("highlight contrast", Key::Step(Param::Highlight)),
    ("highlights", Key::Step(Param::Highlight)),
    ("highlight", Key::Step(Param::Highlight)),
    ("contrast (shadows)", Key::Step(Param::Shadow)),
    ("contrast (shadow)", Key::Step(Param::Shadow)),
    ("contrast(shadow)", Key::Step(Param::Shadow)),
    ("contrast - shadow", Key::Step(Param::Shadow)),
    ("contrast shadows", Key::Step(Param::Shadow)),
    ("contrast shadow", Key::Step(Param::Shadow)),
    ("contrast (low)", Key::Step(Param::Shadow)),
    ("shadow contrast", Key::Step(Param::Shadow)),
    ("shadows", Key::Step(Param::Shadow)),
    ("shadow", Key::Step(Param::Shadow)),
    ("contrast", Key::Step(Param::Contrast)),
    ("sharpness", Key::Step(Param::Sharpness)),
    ("sharpening", Key::Step(Param::Sharpness)),
    ("shading", Key::Step(Param::Shading)),
    ("vignetting", Key::Step(Param::Shading)),
    ("clarity", Key::Step(Param::Clarity)),
    ("hdr tone level", Key::Step(Param::HdrLevel)),
    ("hdr level", Key::Step(Param::HdrLevel)),
    ("color tone", Key::Step(Param::ColorTone)),
    ("colour tone", Key::Step(Param::ColorTone)),
    ("toning", Key::Toning),
    ("filter effect", Key::Filter),
    ("filter", Key::Filter),
    ("grain effect size", Key::GrainSize),
    ("grain size", Key::GrainSize),
    ("size", Key::GrainSize),
    ("grain effect intensity", Key::GrainStrength),
    ("grain intensity", Key::GrainStrength),
    ("grain strength", Key::GrainStrength),
    ("intensity", Key::GrainStrength),
    ("strength", Key::GrainStrength),
    ("grain effect", Key::Grain),
    ("grain", Key::Grain),
    ("white balance compensation", Key::Shift),
    ("white balance shift", Key::Shift),
    ("white balance adjustment", Key::Shift),
    ("white balance fine tune", Key::Shift),
    ("wb compensation", Key::Shift),
    ("wb adjustment", Key::Shift),
    ("wb fine tune", Key::Shift),
    ("wb shift", Key::Shift),
    ("wb adj", Key::Shift),
    ("shift", Key::Shift),
    ("white balance", Key::WhiteBalance),
    ("wb", Key::WhiteBalance),
    ("highlight correction", Key::HighlightCorrection),
    ("shadow correction", Key::ShadowCorrection),
    ("high-iso noise reduction", Key::NoiseReduction),
    ("high iso noise reduction", Key::NoiseReduction),
    ("high-iso nr", Key::NoiseReduction),
    ("high iso nr", Key::NoiseReduction),
    ("noise reduction", Key::NoiseReduction),
    ("exposure compensation", Key::Exposure),
    ("exposure comp", Key::Exposure),
    ("exp. comp", Key::Exposure),
    ("exp comp", Key::Exposure),
    ("ev comp", Key::Exposure),
    ("exposure", Key::Exposure),
    ("ev", Key::Exposure),
    ("iso", Key::Iso),
    ("peripheral illumination correction", Key::Other),
    ("peripheral illumination", Key::Other),
    ("metering", Key::Other),
    ("snap focus distance", Key::Other),
    ("snap distance", Key::Other),
    ("aperture", Key::Other),
    ("shutter speed", Key::Other),
    ("camera", Key::Other),
    ("notes", Key::Other),
];

/// Other ways of writing each base's name.
const BASE_NAMES: &[(&str, Base)] = &[
    ("positive", Base::PositiveFilm),
    ("negative", Base::NegativeFilm),
    ("monochrome", Base::Monotone),
    ("soft monochrome", Base::SoftMonotone),
    ("hard monochrome", Base::HardMonotone),
    ("soft bw", Base::SoftMonotone),
    ("hard bw", Base::HardMonotone),
    ("hi contrast bw", Base::HiContrastBw),
    ("high contrast bw", Base::HiContrastBw),
    ("hi contrast black and white", Base::HiContrastBw),
    ("high contrast black and white", Base::HiContrastBw),
    ("cinema yellow", Base::CinemaYellow),
    ("cinema y", Base::CinemaYellow),
    ("cine yellow", Base::CinemaYellow),
    ("cinema green", Base::CinemaGreen),
    ("cinema g", Base::CinemaGreen),
    ("cine green", Base::CinemaGreen),
    ("cross process", Base::CrossProcessing),
    ("cross processed", Base::CrossProcessing),
    ("bleach", Base::BleachBypass),
    ("hdr", Base::HdrTone),
];

/// Lower case, one kind of minus, one kind of space.
fn plain(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{2212}' | '\u{2010}'..='\u{2015}' | '\u{FE63}' | '\u{FF0D}' => '-',
            '\u{FF0B}' => '+',
            '\u{FF1A}' => ':',
            '\u{FF08}' => '(',
            '\u{FF09}' => ')',
            '\u{FF06}' => '&',
            '\u{B1}' => ' ',
            c if c != '\n' && c.is_whitespace() => ' ',
            c => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}

/// A base's name with only its words left: "Hi-Contrast B&W" is
/// "hi contrast bw".
fn words(text: &str) -> String {
    let text = plain(text).replace("b&w", "bw").replace("b & w", "bw").replace('&', " and ");
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

fn is_word(c: Option<char>) -> bool {
    c.is_some_and(char::is_alphanumeric)
}

/// The base named in `text`, the longest name winning: "soft monotone" is not
/// "monotone".
fn find_base(text: &str) -> Option<Base> {
    let text = format!(" {} ", words(text));
    BASES
        .iter()
        .map(|b| (words(b.label()), *b))
        .chain(BASE_NAMES.iter().map(|(n, b)| (n.to_string(), *b)))
        .filter(|(n, _)| text.contains(&format!(" {n} ")))
        .max_by_key(|(n, _)| n.len())
        .map(|(_, b)| b)
}

/// One setting found in a line, and the text after it up to the next one.
struct Found<'a> {
    key: Key,
    written: &'a str,
    value: &'a str,
}

fn settings_in(line: &str) -> Vec<Found<'_>> {
    // (start, end of the name, key)
    let mut hits: Vec<(usize, usize, Key)> = Vec::new();
    let mut at = 0;
    while at < line.len() {
        if !line.is_char_boundary(at) || is_word(line[..at].chars().next_back()) {
            at += 1;
            continue;
        }
        let best = NAMES
            .iter()
            .filter(|(n, _)| line[at..].starts_with(n))
            .filter(|(n, _)| !is_word(line[at + n.len()..].chars().next()))
            .max_by_key(|(n, _)| n.len());
        match best {
            Some((n, key)) => {
                hits.push((at, at + n.len(), *key));
                at += n.len();
            }
            None => at += 1,
        }
    }
    let mut out = Vec::new();
    for (i, (start, end, key)) in hits.iter().enumerate() {
        let stop = hits.get(i + 1).map_or(line.len(), |h| h.0);
        out.push(Found { key: *key, written: &line[*start..*end], value: tidy(&line[*end..stop]) });
    }
    out
}

/// A value without the punctuation that joined it to its name or the next.
fn tidy(value: &str) -> &str {
    let value = value.trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, ':' | '=' | ',' | ';' | '|' | '/' | '•' | '·' | '*' | '>')
    });
    // " - " between a name and its value, but not the minus of "-2".
    value.strip_prefix("- ").map_or(value, str::trim_start).trim_end_matches([' ', '-'])
}

/// The first whole number in `value`: `Err` when there is one and it carries a
/// fraction, which no setting takes.
fn whole(value: &str) -> Option<Result<i16, ()>> {
    let start = value.find(|c: char| c.is_ascii_digit())?;
    let digits: String = value[start..].chars().take_while(char::is_ascii_digit).collect();
    let rest = &value[start + digits.len()..];
    if rest.starts_with('.') && rest[1..].starts_with(|c: char| c.is_ascii_digit() && c != '0') {
        return Some(Err(()));
    }
    let n: i16 = digits.parse().ok()?;
    let sign = value[..start].trim_end().chars().next_back();
    Some(Ok(if sign == Some('-') { -n } else { n }))
}

fn choice(p: Param, value: &str) -> Option<i16> {
    let Scale::Choices(first, names) = p.scale() else { return None };
    let value = format!(" {} ", words(value));
    let short = |n: &str| match n {
        "Medium" => Some("med"),
        "Black & White" => Some("bw"),
        "Cool" => Some("cold"),
        "Basic" => Some("blue"),
        _ => None,
    };
    let has = |n: &str| value.contains(&format!(" {n} "));
    names.iter().position(|n| has(&words(n)) || short(n).is_some_and(has)).map(|i| first + i as i16)
}

/// Steps toward one of two colours, written `A2`, `A:2`, `amber 2` or `+2 A`.
fn toward(value: &str, letter: char, name: &str) -> i8 {
    let chars: Vec<char> = value.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let word_start = i == 0 || !chars[i - 1].is_alphabetic();
        let rest: String = chars[i..].iter().collect();
        let after = if word_start && rest.starts_with(name) {
            Some(i + name.chars().count())
        } else if word_start && chars[i] == letter && !is_letter(chars.get(i + 1)) {
            Some(i + 1)
        } else {
            None
        };
        if let Some(mut j) = after {
            while chars.get(j).is_some_and(|c| matches!(c, ' ' | ':' | '+' | '=')) {
                j += 1;
            }
            let digits: String = chars[j..].iter().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(n) = digits.parse::<i8>() {
                return n.min(14);
            }
        }
        i += 1;
    }
    0
}

fn is_letter(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_alphabetic())
}

fn read_shift(value: &str, beside: &mut Beside) -> bool {
    let amber = toward(value, 'a', "amber") - toward(value, 'b', "blue");
    let green = toward(value, 'g', "green") - toward(value, 'm', "magenta");
    if amber == 0 && green == 0 {
        return false;
    }
    beside.shift_amber = amber;
    beside.shift_green = green;
    true
}

const WHITE_BALANCES: &[(&str, &str)] = &[
    ("multi auto", "Multi Auto"),
    ("multi-auto", "Multi Auto"),
    ("auto white balance", "Auto"),
    ("awb", "Auto"),
    ("auto", "Auto"),
    ("daylight", "Daylight"),
    ("sunny", "Daylight"),
    ("shade", "Shade"),
    ("cloudy", "Cloudy"),
    ("fluorescent", "Fluorescent"),
    ("tungsten", "Tungsten"),
    ("incandescent", "Tungsten"),
    ("cte", "CTE"),
    ("manual", "Manual"),
];

fn read_white_balance(value: &str) -> Option<String> {
    // A colour temperature: four or five digits.
    let digits: String = value
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .filter(|c| *c != ',')
        .take_while(char::is_ascii_digit)
        .collect();
    if let Ok(k) = digits.parse::<u32>() {
        if (2000..=15000).contains(&k) {
            return Some(format!("{k} K"));
        }
    }
    WHITE_BALANCES.iter().find(|(n, _)| value.contains(n)).map(|(_, name)| name.to_string())
}

/// The original spelling of `value`, a slice of `line`'s plain form. The two
/// differ in length when a character does, so this looks for it again.
fn as_written(line: &str, value: &str) -> String {
    let wanted = value.chars().count();
    let chars: Vec<char> = line.chars().collect();
    (0..chars.len().saturating_sub(wanted.saturating_sub(1)))
        .map(|i| chars[i..i + wanted].iter().collect::<String>())
        .find(|s| plain(s) == value)
        .unwrap_or_else(|| value.to_string())
}

/// What a line says before its first setting: "Negative Film · Sat +2, …".
fn lead_of(original: &str, found: &[Found]) -> Option<String> {
    let first = plain(original).find(found.first()?.written)?;
    let lead: String = original.chars().take(plain(original)[..first].chars().count()).collect();
    let lead = lead.trim_matches(|c: char| !c.is_alphanumeric() && !matches!(c, ')' | '!' | '?'));
    (!lead.is_empty()).then(|| lead.to_string())
}

fn strip_bullet(line: &str) -> &str {
    line.trim().trim_start_matches(['•', '·', '*', '#', '>', '–', '—', '▪', '●']).trim()
}

pub fn parse(text: &str) -> Parsed {
    let mut out = Parsed::default();
    let mut values = Values::new();
    let mut base = None;
    let mut toning: Option<(String, String)> = None;
    // Lines, and starts of lines, that are not settings: a title is one of
    // them, and perhaps the base.
    let mut spare: Vec<String> = Vec::new();

    for original in text.lines() {
        let original = strip_bullet(original);
        if original.is_empty() {
            continue;
        }
        let line = plain(original);
        let found = settings_in(&line);
        // A setting has a value. A line of prose that happens to say
        // "contrast" does not.
        let mut used = false;
        for f in &found {
            let value = f.value;
            if value.is_empty() {
                continue;
            }
            used |= match f.key {
                Key::Base => match find_base(value) {
                    Some(b) => {
                        base = base.or(Some(b));
                        true
                    }
                    None => false,
                },
                Key::Step(p) => read_param(p, value, &as_written(original, value), &mut values, &mut out),
                Key::Toning => {
                    toning = Some((value.to_string(), as_written(original, value)));
                    true
                }
                Key::Filter => read_filter(value, &mut values),
                Key::Grain => read_grain(value, &mut values),
                Key::GrainSize => {
                    choice(Param::GrainSize, value).map(|v| values.insert(Param::GrainSize, v)).is_some()
                }
                Key::GrainStrength => choice(Param::GrainStrength, value)
                    .map(|v| values.insert(Param::GrainStrength, v))
                    .is_some(),
                Key::WhiteBalance => {
                    let shifted = read_shift(value, &mut out.beside);
                    let wb = read_white_balance(value);
                    let known = wb.is_some();
                    out.beside.white_balance = out.beside.white_balance.take().or(wb);
                    known || shifted
                }
                Key::Shift => read_shift(value, &mut out.beside) || value.starts_with('0'),
                Key::HighlightCorrection => {
                    out.beside.highlight_correction = Some(as_written(original, value));
                    true
                }
                Key::ShadowCorrection => {
                    out.beside.shadow_correction = Some(as_written(original, value));
                    true
                }
                Key::NoiseReduction => {
                    out.beside.noise_reduction = Some(as_written(original, value));
                    true
                }
                Key::Iso if value.contains(|c: char| c.is_ascii_digit()) || value.contains("auto") => {
                    out.beside.iso = Some(as_written(original, value));
                    true
                }
                Key::Exposure if value.contains(|c: char| c.is_ascii_digit()) => {
                    out.beside.exposure = Some(as_written(original, value));
                    true
                }
                Key::Iso | Key::Exposure => false,
                Key::Other => true,
            };
        }
        if !used {
            spare.push(original.to_string());
        } else if let Some(lead) = lead_of(original, &found) {
            spare.push(lead);
        }
    }

    // A base on a line of its own, or in the title, when nothing named one.
    if base.is_none() {
        let line = spare
            .iter()
            .position(|l| find_base(l).is_some_and(|b| words(l) == words(b.label())))
            .or_else(|| spare.iter().position(|l| find_base(l).is_some()));
        if let Some(i) = line {
            base = find_base(&spare[i]);
            if base.is_some_and(|b| words(&spare[i]) == words(b.label())) {
                spare.remove(i);
            }
        }
    }

    if let Some((value, written)) = toning {
        match base.and_then(|b| b.params().into_iter().find(|p| p.label() == "Toning")) {
            Some(p) => {
                read_param(p, &value, &written, &mut values, &mut out);
            }
            None if choice(Param::ToningMono, &value) == Some(0) => {}
            None => out.problems.push(format!("Toning {written}")),
        }
    }

    out.name = spare.iter().map(|l| as_name(l)).find(|l| !l.is_empty() && l.chars().count() <= 60);
    if let Some(b) = base {
        let params = b.params();
        for p in values.keys().filter(|p| !params.contains(p)) {
            // Being told that a filter that is off does not exist helps no one.
            if p.depends_on().is_none() && !(matches!(p, Param::Grain | Param::Filter) && values[p] == 0) {
                out.problems.push(format!("{} has no {}", b.label(), p.label()));
            }
        }
        out.given = params.into_iter().filter(|p| values.contains_key(p)).collect();
        out.look = Some(Look::new(b, values));
    } else {
        out.given = values.keys().copied().collect();
    }
    out
}

fn read_param(p: Param, value: &str, written: &str, values: &mut Values, out: &mut Parsed) -> bool {
    if let Some(v) = choice(p, value) {
        values.insert(p, v);
        return true;
    }
    match whole(value) {
        Some(Ok(n)) if matches!(p.scale(), Scale::Steps) && p.accepts(n) => {
            values.entry(p).or_insert(n);
            true
        }
        Some(_) => {
            out.problems.push(format!("{} {written}", p.label()));
            true
        }
        None => false,
    }
}

fn read_filter(value: &str, values: &mut Values) -> bool {
    if words(value).split(' ').any(|w| w == "off" || w == "none") {
        values.insert(Param::Filter, 0);
        return true;
    }
    // The camera's four presets.
    const PRESETS: [[i16; 3]; 4] = [[10, 70, 20], [40, 50, 10], [90, 20, -10], [120, -10, -10]];
    let letter = |c: char| -> Option<i16> {
        let at = value.find(c).filter(|i| !is_word(value[..*i].chars().next_back()))?;
        let rest = value[at + 1..].trim_start_matches([' ', ':', '=']);
        whole(&rest[..rest.find([',', ' ', '/', '%']).unwrap_or(rest.len())])?.ok()
    };
    let mix = match (letter('r'), letter('g'), letter('b')) {
        (Some(r), Some(g), Some(b)) => Some([r, g, b]),
        _ => match whole(value) {
            Some(Ok(n @ 1..=4)) => Some(PRESETS[n as usize - 1]),
            _ => None,
        },
    };
    let Some([r, g, b]) = mix else { return false };
    values.extend([
        (Param::Filter, 1),
        (Param::FilterRed, r),
        (Param::FilterGreen, g),
        (Param::FilterBlue, b),
    ]);
    true
}

/// "On", "Off", "Weak", "Medium, High", or the GR III's 1 to 3.
fn read_grain(value: &str, values: &mut Values) -> bool {
    let w = words(value);
    let has = |n: &str| w.split(' ').any(|x| x == n);
    if has("off") || has("none") || w == "0" {
        values.insert(Param::Grain, 0);
        return true;
    }
    let strength = match () {
        _ if has("weak") || has("low") => Some(0),
        _ if has("strong") || has("high") => Some(2),
        _ if has("medium") || has("med") => Some(1),
        _ => match whole(value) {
            Some(Ok(n @ 1..=3)) => Some(n - 1),
            _ => None,
        },
    };
    let size = match () {
        _ if has("small") => Some(0),
        _ if has("large") => Some(2),
        _ => None,
    };
    if strength.is_none() && size.is_none() && !has("on") {
        return false;
    }
    values.insert(Param::Grain, 1);
    if let Some(s) = strength {
        values.insert(Param::GrainStrength, s);
    }
    if let Some(s) = size {
        values.insert(Param::GrainSize, s);
    }
    true
}

/// A title without what titles come wrapped in.
fn as_name(line: &str) -> String {
    let line = line.trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, ':' | '-' | '"' | '“' | '”' | '*' | '_' | '#' | '|')
    });
    let lower = plain(line);
    for prefix in ["recipe:", "recipe name:", "name:", "title:"] {
        if lower.starts_with(prefix) {
            return line.chars().skip(prefix.chars().count()).collect::<String>().trim().to_string();
        }
    }
    line.to_string()
}

/// A recipe as text: complete, in the camera's own words and order, and
/// readable by `parse`.
pub fn format(name: &str, look: &Look, beside: &Beside) -> String {
    let mut out = format!("{}\n\nImage Control: {}\n", name.trim(), look.base.label());
    let mut line = |label: &str, value: String| {
        out.push_str(label);
        out.push_str(": ");
        out.push_str(&value);
        out.push('\n');
    };
    for (p, v) in &look.values {
        let off = p.depends_on().is_some_and(|d| look.get(d) == Some(0));
        match p {
            _ if off => {}
            Param::Filter if *v == 1 => {
                let percent = |p| look.get(p).unwrap_or(0);
                let (r, g, b) =
                    (percent(Param::FilterRed), percent(Param::FilterGreen), percent(Param::FilterBlue));
                line(p.label(), format!("R {r:+}, G {g:+}, B {b:+}"));
            }
            Param::FilterRed | Param::FilterGreen | Param::FilterBlue => {}
            _ => line(p.label(), p.show(*v)),
        }
    }
    let shift = beside.shift();
    match (&beside.white_balance, &shift) {
        (Some(wb), Some(s)) => line("White Balance", format!("{wb}, {s}")),
        (Some(wb), None) => line("White Balance", wb.clone()),
        (None, Some(s)) => line("White Balance Shift", s.clone()),
        (None, None) => {}
    }
    for (label, value) in [
        ("Highlight Correction", &beside.highlight_correction),
        ("Shadow Correction", &beside.shadow_correction),
        ("Noise Reduction", &beside.noise_reduction),
        ("ISO", &beside.iso),
        ("Exposure Compensation", &beside.exposure),
    ] {
        if let Some(v) = value {
            line(label, v.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Param::*;

    fn steps(p: &Parsed, want: &[(Param, i16)]) {
        let look = p.look.as_ref().expect("a base");
        for (param, value) in want {
            assert_eq!(look.get(*param), Some(*value), "{param:?} in {p:#?}");
        }
    }

    #[test]
    fn a_list_in_the_cameras_own_words() {
        let p = parse(
            "Quiet Life\n\nImage Control: Positive Film\nSaturation: +1\nHue: 0\n\
             High/Low Key Adjustment: 0\nContrast: -1\nContrast (Highlight): -2\n\
             Contrast (Shadow): -2\nSharpness: ±0\nShading: 0\nClarity: +1\n\
             White Balance: Daylight\nWB Shift: A1, G1\nHighlight Correction: Auto\nISO: up to 3200",
        );
        assert_eq!(p.name.as_deref(), Some("Quiet Life"));
        assert_eq!(p.look.as_ref().unwrap().base, Base::PositiveFilm);
        steps(&p, &[(Saturation, 1), (Key, 0), (Contrast, -1), (Highlight, -2), (Shadow, -2), (Clarity, 1)]);
        assert_eq!(p.beside.white_balance.as_deref(), Some("Daylight"));
        assert_eq!((p.beside.shift_amber, p.beside.shift_green), (1, 1));
        assert_eq!(p.beside.highlight_correction.as_deref(), Some("Auto"));
        assert_eq!(p.beside.iso.as_deref(), Some("up to 3200"));
        assert_eq!(p.problems, Vec::<String>::new());
    }

    #[test]
    fn everything_on_one_line_with_a_real_minus_sign() {
        let p = parse(
            "Negative Film · Sat +2, Hue 0, Key +1, Contrast +3, Highlight −4, Shadow −1, Sharpness +1",
        );
        assert_eq!(p.look.as_ref().unwrap().base, Base::NegativeFilm);
        steps(&p, &[(Saturation, 2), (Key, 1), (Contrast, 3), (Highlight, -4), (Shadow, -1), (Sharpness, 1)]);
        assert_eq!(p.name, None, "a base is not a title");

        let p = parse("Kodak Afternoon: Positive Film, sat +1, contrast -1");
        assert_eq!(p.look.as_ref().unwrap().base, Base::PositiveFilm);
        steps(&p, &[(Saturation, 1), (Contrast, -1)]);
    }

    #[test]
    fn bullets_markdown_and_dashes_between() {
        let p = parse(
            "## Tokyo Rain\n- **Image control** – Cinema (Green)\n• Saturation - -2\n\
             * Contrast (Highlights) = +1\n- Toning: High\n- Grain Effect: On, Small, Low\n- WB: 5,200K A2 M3",
        );
        assert_eq!(p.name.as_deref(), Some("Tokyo Rain"));
        assert_eq!(p.look.as_ref().unwrap().base, Base::CinemaGreen);
        steps(
            &p,
            &[
                (Saturation, -2),
                (Highlight, 1),
                (ToningCinema, 2),
                (Grain, 1),
                (GrainSize, 0),
                (GrainStrength, 0),
            ],
        );
        assert_eq!(p.beside.white_balance.as_deref(), Some("5200 K"));
        assert_eq!((p.beside.shift_amber, p.beside.shift_green), (2, -3));
    }

    #[test]
    fn toning_means_what_its_base_says() {
        steps(&parse("Image Control: Monotone\nToning: Sepia"), &[(ToningMono, 1)]);
        steps(&parse("Toning: +3\nImage Control: Retro"), &[(ToningRetro, 3)]);
        steps(&parse("Bleach Bypass\nToning: Cold"), &[(ToningBleach, 2)]);
        steps(
            &parse("Image Control: HDR Tone\nToning: B&W\nHDR Tone Level: High"),
            &[(ToningHdr, 1), (HdrLevel, 3)],
        );
        // A setting its base lacks is said, and not dropped in silence.
        let p = parse("Image Control: Vivid\nToning: Sepia");
        assert_eq!(p.problems, ["Toning Sepia"]);
        assert!(parse("Image Control: Vivid\nToning: Off").problems.is_empty());
    }

    #[test]
    fn the_black_and_white_filter_and_its_presets() {
        let p = parse("Hi-Contrast B&W\nFilter Effect: 3\nGrain Effect: 2");
        assert_eq!(p.look.as_ref().unwrap().base, Base::HiContrastBw);
        steps(&p, &[(Filter, 1), (FilterRed, 90), (FilterGreen, 20), (FilterBlue, -10), (GrainStrength, 1)]);
        steps(
            &parse("Monotone\nFilter Effect: R +120, G -10, B -10"),
            &[(FilterRed, 120), (FilterGreen, -10), (FilterBlue, -10)],
        );
        steps(&parse("High Contrast Black & White\nFilter: Off"), &[(Filter, 0)]);
    }

    #[test]
    fn what_cannot_be_used_is_said() {
        let p = parse("Image Control: Standard\nSaturation: +6\nContrast: +1.5\nGrain Effect: On\nHue: 2");
        assert_eq!(p.problems, ["Saturation +6", "Contrast +1.5", "Standard has no Grain Effect"]);
        steps(&p, &[(Saturation, 0), (Contrast, 0), (Hue, 2)]);
        assert_eq!(p.given, [Hue]);
    }

    #[test]
    fn settings_no_one_gave_are_the_bases_own() {
        let p = parse("Image Control: Positive Film\nSaturation: +1");
        steps(&p, &[(Contrast, 3), (Shadow, -2)]);
        assert_eq!(p.given, [Saturation]);
    }

    #[test]
    fn prose_is_not_settings() {
        let p = parse("I love the contrast on this one, and the shadows are deep.\nWhat a day!");
        assert!(p.look.is_none());
        assert!(p.given.is_empty(), "{p:#?}");
        assert!(parse("").look.is_none());
    }

    #[test]
    fn a_recipe_reads_back_as_written() {
        for base in super::super::BASES {
            for end in 0..2 {
                let mut look = Look::new(
                    base,
                    base.params()
                        .into_iter()
                        .map(|p| (p, if end == 0 { p.range().0 } else { p.range().1 }))
                        .collect(),
                );
                let beside = Beside {
                    white_balance: Some("Multi Auto".into()),
                    shift_amber: 6,
                    shift_green: -2,
                    shadow_correction: Some("Normal".into()),
                    exposure: Some("-0.3".into()),
                    ..Beside::default()
                };
                let text = format("Night Window", &look, &beside);
                let p = parse(&text);
                // What a switched-off effect would have used is not written.
                for p in base.params() {
                    if p.depends_on().is_some_and(|d| look.get(d) == Some(0)) {
                        look.values.insert(p, base.factory(p));
                    }
                }
                assert_eq!(p.look.as_ref(), Some(&look), "{text}");
                assert_eq!(p.beside, beside, "{text}");
                assert_eq!(p.name.as_deref(), Some("Night Window"));
                assert_eq!(p.problems, Vec::<String>::new(), "{text}");
            }
        }
    }
}
