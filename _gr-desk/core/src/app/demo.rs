//! A camera and a card to try the app on, without either.
//!
//! The demo camera follows the real one's rules: it lists what is in its own
//! memory and on its card, and refuses to have anything removed. The demo card
//! is the same card in a reader, so marks made on one show up on the other.
//! The photos are the author's; their dates, exposures and recipes are made up.

use crate::photo::{self, write};
use crate::recipe::{Base, Beside, Look, Param};
use crate::source::folder::Folder;
use crate::source::{File, Info, Kind, Memory, Removal, Source};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

macro_rules! photos {
    ($($n:literal)*) => { [$(include_bytes!(concat!("../../../demo/photos/", $n, ".jpg"))),*] };
}

const PHOTOS: [&[u8]; 28] = photos!(
    "01" "02" "03" "04" "05" "06" "07" "08" "09" "10" "11" "12" "13" "14"
    "15" "16" "17" "18" "19" "20" "21" "22" "23" "24" "25" "26" "27" "28"
);

/// Photos to look at a recipe on when there are none of your own: a coloured
/// wall, people, greenery, a night scene.
const SAMPLES: [usize; 4] = [18, 6, 14, 11];

pub fn sample(n: usize) -> Option<&'static [u8]> {
    SAMPLES.get(n).map(|i| PHOTOS[i - 1])
}

struct Scene {
    photo: usize,
    /// How many frames were taken of it.
    frames: usize,
    day: u32,
    time: (u32, u32),
    shutter: u32,
    aperture: u32,
    iso: u16,
    ev: i32,
    crop: u8,
    recipe: usize,
    raw: bool,
}

#[rustfmt::skip]
#[allow(clippy::too_many_arguments)]
const SCENES: [Scene; 28] = {
    const fn s(photo: usize, frames: usize, day: u32, time: (u32, u32), shutter: u32, aperture: u32, iso: u16, ev: i32, crop: u8, recipe: usize, raw: bool) -> Scene {
        Scene { photo, frames, day, time, shutter, aperture, iso, ev, crop, recipe, raw }
    }
    [
        s( 1, 1, 12, ( 8, 14), 1000, 80,  200, -1, 0, 0, true),
        s( 2, 1, 12, ( 8, 52),  640, 56,  200, -1, 0, 0, false),
        s( 3, 4, 12, ( 9, 20),  500, 56,  200,  0, 0, 0, true),
        s( 4, 1, 12, (10,  5),  800, 80,  200,  0, 0, 0, false),
        s( 5, 2, 12, (10, 41),  250, 40,  200,  0, 5, 1, true),
        s( 6, 3, 12, (13, 26),   60, 28, 1600,  0, 5, 1, true),
        s( 7, 1, 12, (13, 40),  125, 28,  400,  1, 6, 1, false),
        s( 8, 2, 12, (17, 48),   30, 28, 3200, -2, 0, 3, false),
        s( 9, 2, 12, (18, 12),   30, 28, 6400, -2, 0, 3, false),
        s(10, 1, 12, (18, 30),   60, 28, 3200, -3, 0, 3, false),
        s(11, 2, 12, (18, 55),   30, 28, 6400, -2, 0, 3, true),
        s(12, 1, 12, (19, 37),   15, 28, 6400, -2, 0, 3, false),
        s(13, 4, 13, ( 9,  2),  320, 40,  200,  0, 0, 0, false),
        s(14, 1, 13, (11, 18),  500, 80,  200,  0, 0, 1, true),
        s(15, 2, 13, (11, 44),  250, 56,  200, -1, 0, 1, true),
        s(16, 1, 13, (15, 30), 1000, 80,  200,  0, 5, 0, false),
        s(17, 2, 13, (16, 58),   60, 28, 1600, -1, 6, 0, true),
        s(18, 2, 20, (10, 12),  640, 80,  200,  0, 0, 2, true),
        s(19, 1, 20, (10, 40),  500, 56,  200,  0, 5, 2, false),
        s(20, 1, 20, (11,  3),  800, 80,  200,  0, 5, 2, false),
        s(21, 1, 20, (11, 25),  800, 80,  200,  0, 0, 2, true),
        s(22, 3, 20, (13,  7),  500, 56,  200,  0, 0, 2, false),
        s(23, 1, 20, (15, 51),  125, 28,  400,  0, 0, 2, false),
        s(24, 3, 20, (16, 22),  250, 40,  200, -1, 0, 1, true),
        s(25, 1, 20, (18,  9),  500, 80,  200, -1, 0, 1, false),
        s(26, 1, 20, (18, 20),  400, 80,  200, -1, 0, 4, true),
        s(27, 2, 20, (18, 41),  250, 56,  200, -2, 0, 4, false),
        s(28, 1, 20, (19,  5),  250, 40,  400, -1, 0, 4, false),
    ]
};

fn recipes() -> [(Look, Beside); 5] {
    use Param::*;
    let look = |base, values: &[(Param, i16)]| {
        let mut look = Look::factory(base);
        look.values.extend(values.iter().copied());
        look
    };
    let wb = |name: &str, amber, green| Beside {
        white_balance: Some(name.into()),
        shift_amber: amber,
        shift_green: green,
        highlight_correction: Some("Auto".into()),
        ..Beside::default()
    };
    [
        (Look::factory(Base::PositiveFilm), wb("Multi Auto", 0, 0)),
        (
            look(Base::PositiveFilm, &[(Saturation, -1), (Highlight, -3), (Shadow, 1), (Clarity, 1)]),
            wb("Daylight", 2, 1),
        ),
        (
            look(Base::NegativeFilm, &[(Saturation, 2), (Hue, -1), (Contrast, 2), (Shading, -1)]),
            wb("Daylight", 4, 0),
        ),
        (look(Base::CinemaGreen, &[(Saturation, 0), (Contrast, 2), (Shadow, -1)]), wb("CTE", 0, -2)),
        (
            look(
                Base::HiContrastBw,
                &[(Clarity, 2), (Filter, 1), (FilterRed, 90), (FilterGreen, 20), (FilterBlue, -10)],
            ),
            wb("Auto", 0, 0),
        ),
    ]
}

pub struct Demo {
    card: PathBuf,
    internal: PathBuf,
}

impl Demo {
    /// Writes a fresh card, whatever was done to the last one.
    pub fn build(dir: &Path) -> io::Result<Demo> {
        let _ = fs::remove_dir_all(dir);
        let demo = Demo { card: dir.join("card"), internal: dir.join("internal") };
        let recipes = recipes();
        let mut number = 412u32;
        std::thread::scope(|scope| {
            let mut writers = Vec::new();
            for (at, scene) in SCENES.iter().enumerate() {
                // The last hour of the first day went to the camera's own
                // memory: the card was full.
                let root = if (9..12).contains(&at) { &demo.internal } else { &demo.card };
                let folder = root.join("DCIM").join(if scene.day < 20 { "100RICOH" } else { "101RICOH" });
                let first = number;
                number += scene.frames as u32;
                let recipe = &recipes[scene.recipe];
                writers.push(scope.spawn(move || write_scene(scene, &folder, first, recipe)));
            }
            writers.into_iter().try_for_each(|w| w.join().expect("writing the demo card"))
        })?;
        Ok(demo)
    }

    pub fn card(&self) -> Folder {
        Folder::card(&self.card, "Demo card").demo()
    }

    pub fn camera(&self) -> Arc<dyn Source> {
        Arc::new(DemoCamera { card: self.card(), internal: Folder::card(&self.internal, "").demo() })
    }
}

fn write_scene(scene: &Scene, folder: &Path, first: u32, recipe: &(Look, Beside)) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let original = PHOTOS[scene.photo - 1];
    for frame in 0..scene.frames {
        let picture = match frame {
            0 => original.to_vec(),
            // The second frame of three or four is the one that moved.
            n => photo::moments_later(
                original,
                [0.5, 0.1, 0.9][n - 1],
                [0.5, 0.8, 0.2][n - 1],
                if n == 1 && scene.frames > 2 { 14 } else { 0 },
            )
            .unwrap_or_else(|| original.to_vec()),
        };
        let preview = photo::shrink_jpeg(&picture, 720).unwrap_or_default();
        let number = first + frame as u32;
        let shot = write::Shot {
            picture: &picture,
            preview: &preview,
            model: "RICOH GR IV",
            taken: &format!(
                "2026-12-{:02}T{:02}:{:02}:{:02}",
                scene.day,
                scene.time.0,
                scene.time.1,
                7 + frame * 2
            ),
            orientation: 1,
            shutter: (1, scene.shutter),
            aperture: scene.aperture,
            iso: scene.iso,
            ev: scene.ev,
            crop: scene.crop,
            snap: scene.photo % 3 == 0,
            look: &recipe.0,
            beside: &recipe.1,
            shutter_count: number + 1200,
        };
        let when = chrono::NaiveDateTime::parse_from_str(shot.taken, "%Y-%m-%dT%H:%M:%S")
            .ok()
            .and_then(|t| t.and_local_timezone(chrono::Local).earliest());
        let write = |ending: &str, bytes: Vec<u8>| -> io::Result<()> {
            let path = folder.join(format!("R{number:07}.{ending}"));
            fs::write(&path, bytes)?;
            if let Some(when) = when {
                fs::File::options().write(true).open(&path)?.set_modified(when.into())?;
            }
            Ok(())
        };
        write("JPG", write::jpeg(&shot))?;
        if scene.raw {
            write("DNG", write::dng(&shot))?;
        }
    }
    Ok(())
}

struct DemoCamera {
    card: Folder,
    internal: Folder,
}

impl DemoCamera {
    fn part(&self, file: &File) -> &Folder {
        match file.memory {
            Memory::Internal => &self.internal,
            _ => &self.card,
        }
    }
}

impl Source for DemoCamera {
    fn info(&self) -> Info {
        Info {
            id: "demo:usb".into(),
            kind: Kind::Camera,
            name: "RICOH GR IV".into(),
            place: "USB".into(),
            removal: Removal::Never,
            battery: Some(78),
            free: None,
            total: None,
            demo: true,
        }
    }

    fn list(&self, progress: &dyn Fn(u8)) -> io::Result<Vec<File>> {
        let mut files = self.card.list(progress)?;
        files.extend(
            self.internal.list(progress)?.into_iter().map(|f| File { memory: Memory::Internal, ..f }),
        );
        Ok(files)
    }

    fn read(&self, file: &File, offset: u64, length: u64) -> io::Result<Vec<u8>> {
        self.part(file).read(file, offset, length)
    }

    fn unseen(&self) -> Option<usize> {
        Some(0)
    }
}
