//! The app as the interface sees it, on the demo camera and card.

use gr_desk_core::app::{App, NoCameras};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Desk {
    app: Arc<App>,
    events: Arc<Mutex<Vec<Value>>>,
    dir: tempfile::TempDir,
}

impl Desk {
    fn new() -> Desk {
        let dir = tempfile::tempdir().unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));
        let app = open_in(dir.path(), &events);
        Desk { app, events, dir }
    }

    fn ask(&self, name: &str, args: Value) -> Value {
        self.app.handle(name, args).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    /// Waits for an event that `wanted` accepts.
    fn hear(&self, wanted: impl Fn(&Value) -> bool) -> Value {
        let until = Instant::now() + Duration::from_secs(60);
        while Instant::now() < until {
            if let Some(e) = self.events.lock().unwrap().iter().find(|e| wanted(e)) {
                return e.clone();
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("nothing came");
    }
}

fn open_in(dir: &Path, events: &Arc<Mutex<Vec<Value>>>) -> Arc<App> {
    let mail = events.clone();
    App::new(dir.join("app"), Box::new(NoCameras), Box::new(move |e| mail.lock().unwrap().push(e))).unwrap()
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().unwrap()
}

fn numbers(shots: &Value, wanted: impl Fn(&Value) -> bool) -> Vec<u64> {
    list(shots).iter().filter(|s| wanted(s)).map(|s| s["n"].as_u64().unwrap()).collect()
}

fn files_under(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut waiting = vec![dir.to_path_buf()];
    while let Some(d) = waiting.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            if e.path().is_dir() {
                waiting.push(e.path());
            } else {
                out.push(e.path().strip_prefix(dir).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn cull_over_the_cable_and_finish_on_the_card() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    let ids: Vec<_> = list(&sources).iter().map(|s| s["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(ids[0], "demo:usb");
    assert_eq!(sources[0]["removal"], "never");
    assert_eq!(sources[1]["removal"], "forever");

    // Over the cable.
    let usb = desk.ask("open", json!({ "id": ids[0] }));
    assert_eq!(usb["unseen"], 0, "the camera says that this is everything");
    let session = &usb["session"];
    let on_card = numbers(&usb["shots"], |s| s["internal"] == false);
    let internal = numbers(&usb["shots"], |s| s["internal"] == true);
    assert!(on_card.len() > 30 && internal.len() > 3, "{} and {}", on_card.len(), internal.len());

    let doomed = [on_card[2], on_card[3], internal[0]];
    desk.ask("mark", json!({ "session": session, "shots": doomed, "mark": "remove" }));
    desk.ask("mark", json!({ "session": session, "shots": [on_card[4]], "mark": "keep" }));
    let refused = desk
        .app
        .handle("remove", json!({ "session": session, "shots": doomed, "kinds": ["jpeg", "raw"] }))
        .unwrap_err();
    assert!(refused.contains("card in a reader"), "{refused}");
    let names = |shots: &Value, mark: &str| -> Vec<String> {
        list(shots).iter().filter(|s| s["mark"] == mark).map(|s| s["stem"].as_str().unwrap().into()).collect()
    };

    // The card's own tile says what is waiting, before it is opened.
    let sources = desk.ask("sources", json!({}));
    assert_eq!(sources[1]["pending"], 2, "the third is in the camera's own memory");

    // The same shots, now in a reader.
    let card = desk.ask("open", json!({ "id": ids[1] }));
    assert!(
        desk.app.handle("mark", json!({ "session": session, "shots": [0], "mark": "keep" })).is_err(),
        "the camera is no longer open"
    );
    let session = &card["session"];
    let waiting = numbers(&card["shots"], |s| s["mark"] == "remove");
    assert_eq!(waiting.len(), 2);
    assert_eq!(names(&card["shots"], "keep").len(), 1);

    let folder = desk.dir.path().join("app/demo/card");
    let before = files_under(&folder).len();
    let gone = names(&card["shots"], "remove");
    let done = desk
        .ask("remove", json!({ "session": session, "shots": waiting, "kinds": ["jpeg", "raw", "movie"] }));
    assert_eq!(done["failed"], json!([]));
    let left = files_under(&folder);
    assert_eq!(before - left.len(), done["files"].as_u64().unwrap() as usize);
    for stem in gone {
        assert!(left.iter().all(|f| !f.contains(&stem)), "{stem}");
    }
    assert_eq!(desk.ask("sources", json!({}))[1]["pending"], 0);
    // A removed shot has no picture any more.
    assert!(desk.app.picture(&format!("small/{session}/{}", waiting[0])).is_none());
}

#[test]
fn removing_only_the_raw_files_keeps_the_photos() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    let pairs = numbers(&card["shots"], |s| list(&s["files"]).len() == 2);
    let done = desk.ask("remove", json!({ "session": card["session"], "shots": pairs, "kinds": ["raw"] }));
    assert_eq!(done["files"].as_u64().unwrap() as usize, pairs.len());
    assert!(list(&done["shots"]).iter().all(|s| s["gone"].is_null() && list(&s["files"]).len() == 1));
    let left = files_under(&desk.dir.path().join("app/demo/card"));
    assert!(left.iter().all(|f| f.ends_with(".JPG")));
}

#[test]
fn everything_is_imported_once() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    let usb = desk.ask("open", json!({ "id": sources[0]["id"] }));
    let all = numbers(&usb["shots"], |_| true);
    let to = desk.dir.path().join("Pictures");
    let order = json!({ "to": to, "layout": "year", "kinds": ["jpeg", "raw"] });
    let start = json!({ "session": usb["session"], "shots": all, "order": order });

    let told = desk.ask("import.start", start.clone());
    let done = desk.hear(|e| e["type"] == "import" && e["state"] == "done");
    assert_eq!((&done["new"], &done["already"], &done["failed"]), (&told["files"], &json!(0), &json!([])));
    assert_eq!(done["moved"], told["bytes"]);
    let files = files_under(&to);
    assert_eq!(files.len() as u64, told["files"].as_u64().unwrap());
    assert!(files[0].starts_with("2026/2026-12-12/R0000"), "{}", files[0]);
    assert!(files.iter().all(|f| !f.ends_with(".part")));

    // The shots say so from now on, over the cable and on the card.
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    assert!(list(&card["shots"]).iter().all(|s| s["imported"].is_string()));

    // Again, from the card this time: nothing new.
    desk.events.lock().unwrap().clear();
    let all = numbers(&card["shots"], |_| true);
    desk.ask("import.start", json!({ "session": card["session"], "shots": all, "order": order }));
    let done = desk.hear(|e| e["type"] == "import" && e["state"] == "done");
    assert_eq!(done["new"], 0);
    assert_eq!(files_under(&to), files);
}

#[test]
fn copies_go_by_the_date_in_the_photo() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    // As after a copy or a sync: every file is from today.
    let root = desk.dir.path().join("app/demo/card");
    for name in files_under(&root) {
        let file = std::fs::File::options().write(true).open(root.join(name)).unwrap();
        file.set_modified(std::time::SystemTime::now()).unwrap();
    }
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    let all = numbers(&card["shots"], |_| true);
    let to = desk.dir.path().join("Pictures");
    let order = json!({ "to": to, "layout": "day", "kinds": ["jpeg", "raw"] });
    desk.ask("import.start", json!({ "session": card["session"], "shots": all, "order": order }));
    desk.hear(|e| e["type"] == "import" && e["state"] == "done");
    let days: std::collections::BTreeSet<_> =
        files_under(&to).iter().map(|f| f.split('/').next().unwrap().to_string()).collect();
    assert_eq!(days.into_iter().collect::<Vec<_>>(), ["2026-12-12", "2026-12-13", "2026-12-20"]);
    let copy = std::fs::metadata(to.join("2026-12-12/R0000412.JPG")).unwrap().modified().unwrap();
    let copy = chrono::DateTime::<chrono::Local>::from(copy).format("%Y-%m-%d %H:%M").to_string();
    assert_eq!(copy, "2026-12-12 08:14");
}

#[test]
fn a_shot_counts_as_imported_file_by_file() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    let session = &card["session"];
    let pair = numbers(&card["shots"], |s| list(&s["files"]).len() == 2)[0];
    let to = desk.dir.path().join("Pictures");
    let import = |kinds: Value| {
        desk.events.lock().unwrap().clear();
        let order = json!({ "to": to, "layout": "flat", "kinds": kinds });
        desk.ask("import.start", json!({ "session": session, "shots": [pair], "order": order }));
        desk.hear(|e| e["type"] == "import" && e["state"] == "done");
        let shot = desk.hear(|e| e["type"] == "import" && e["state"] == "shot")["shot"].clone();
        assert!(shot["imported"].is_string());
        list(&shot["files"]).iter().map(|f| f["imported"].as_bool().unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(import(json!(["jpeg"])), [true, false], "the raw file is still nowhere else");
    assert_eq!(import(json!(["raw"])), [true, true], "and the JPEG is remembered");

    // Known again after opening the card anew.
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    let shot = &card["shots"][pair as usize];
    assert_eq!(shot["files"][1]["imported"], true);

    // Having been imported is one thing, and still being there another.
    let copies = || desk.ask("copies", json!({ "session": card["session"], "shots": [pair, pair + 1] }));
    assert_eq!(copies(), json!([[pair, ["jpeg", "raw"]], [pair + 1, []]]));
    let copy = |ending: &str| to.join(format!("{}.{ending}", shot["stem"].as_str().unwrap()));
    std::fs::remove_file(copy("DNG")).unwrap();
    std::fs::write(copy("JPG"), b"cut short").unwrap();
    assert_eq!(copies()[0], json!([pair, []]));
}

#[test]
fn nothing_is_imported_onto_the_card_it_comes_from() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    let root = desk.dir.path().join("app/demo/card");
    let import = |to: &Path| {
        let order = json!({ "to": to, "layout": "flat", "kinds": ["jpeg"] });
        desk.app.handle("import.start", json!({ "session": card["session"], "shots": [0], "order": order }))
    };
    let why = import(&root.join("My photos/new")).unwrap_err();
    assert!(why.contains("on the card itself"), "{why}");
    assert!(!root.join("My photos").exists(), "and nothing was made there");

    // Copied to a disk whose name the card has later on: the files are there,
    // and are no copies.
    let away = desk.dir.path().join("Pictures");
    import(&away).unwrap();
    desk.hear(|e| e["type"] == "import" && e["state"] == "done");
    let copies = || desk.ask("copies", json!({ "session": card["session"], "shots": [0] }));
    assert_eq!(copies()[0][1], json!(["jpeg"]));
    std::fs::rename(&away, root.join("Pictures")).unwrap();
    assert_eq!(copies()[0][1], json!([]));
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.join("Pictures"), &away).unwrap();
        assert_eq!(copies()[0][1], json!([]), "however one gets there");
    }
}

#[test]
fn a_mark_is_gone_once_it_has_done_its_work() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    let session = &card["session"];
    let pair = numbers(&card["shots"], |s| list(&s["files"]).len() == 2)[0];
    desk.ask("mark", json!({ "session": session, "shots": [pair], "mark": "remove" }));
    let done = desk.ask("remove", json!({ "session": session, "shots": [pair], "kinds": ["raw"] }));
    assert_eq!(done["shots"][0]["mark"], json!(null));
    // The JPEG was meant to stay, and is not offered for removal next time.
    assert_eq!(desk.ask("sources", json!({}))[1]["pending"], 0);
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    assert_eq!(card["shots"][pair as usize]["mark"], json!(null));
}

#[test]
fn an_import_gives_up_when_the_card_is_gone() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    std::fs::remove_dir_all(desk.dir.path().join("app/demo/card/DCIM/101RICOH")).unwrap();
    let all = numbers(&card["shots"], |_| true);
    let order = json!({ "to": desk.dir.path().join("Pictures"), "layout": "flat", "kinds": ["jpeg", "raw"] });
    let told = desk.ask("import.start", json!({ "session": card["session"], "shots": all, "order": order }));
    let done = desk.hear(|e| e["type"] == "import" && e["state"] == "done");
    assert_eq!(list(&done["failed"]).len(), 3, "it does not try every last one");
    let count = |v: &Value| v.as_u64().unwrap();
    assert!(count(&done["new"]) > 20 && count(&done["left"]) > 10, "{done}");
    assert_eq!(count(&done["new"]) + 3 + count(&done["left"]), count(&told["files"]));
}

#[test]
fn a_raw_file_left_by_its_jpeg_keeps_its_mark_and_its_picture() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    let session = card["session"].clone();
    let pair = numbers(&card["shots"], |s| list(&s["files"]).len() == 2)[0];
    let to = desk.dir.path().join("Pictures");
    let order = json!({ "to": to, "layout": "flat", "kinds": ["jpeg", "raw"] });
    desk.ask("import.start", json!({ "session": session, "shots": [pair], "order": order }));
    desk.hear(|e| e["type"] == "import" && e["state"] == "done");
    desk.ask("mark", json!({ "session": session, "shots": [pair], "mark": "keep" }));
    assert!(desk.app.picture(&format!("full/{session}/{pair}")).is_some());

    desk.ask("remove", json!({ "session": session, "shots": [pair], "kinds": ["jpeg"] }));
    for size in ["small", "full"] {
        let picture = desk.app.picture(&format!("{size}/{session}/{pair}")).expect(size);
        assert!(gr_desk_core::photo::jpeg_size(&picture.bytes).is_some(), "{size}");
    }
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    let shot = &card["shots"][pair as usize];
    assert_eq!((&shot["mark"], &shot["files"][0]["kind"]), (&json!("keep"), &json!("raw")));
    assert_eq!(shot["files"][0]["imported"], true);
}

#[test]
fn trying_it_out_leaves_nothing_behind() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    let marks = json!({ "session": card["session"], "shots": [0, 1, 2], "mark": "remove" });
    desk.ask("mark", marks.clone());
    desk.ask("demo.stop", json!({}));
    assert!(desk.app.handle("mark", marks).is_err(), "it is closed");
    assert_eq!(desk.ask("sources", json!({})), json!([]));

    let sources = desk.ask("demo.start", json!({}));
    assert_eq!(sources[1]["pending"], 0);
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    assert!(list(&card["shots"]).iter().all(|s| s["mark"].is_null()));
}

#[test]
fn recipes_are_found_in_photos_and_kept() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    std::thread::sleep(Duration::from_millis(50));
    assert!(desk.events.lock().unwrap().iter().all(|e| e["type"] != "metas"), "not before it is asked for");
    desk.ask("read", json!({ "session": card["session"] }));
    desk.hear(|e| e["type"] == "read");
    let metas: Vec<Value> = desk
        .events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "metas")
        .flat_map(|e| list(&e["metas"]).clone())
        .collect();
    assert_eq!(metas.len(), list(&card["shots"]).len(), "every shot was read, once");
    let bases: std::collections::BTreeSet<_> =
        metas.iter().map(|m| m[1]["recipe"]["look"]["base"].as_str().unwrap()).collect();
    assert!(bases.contains("negative-film") && bases.contains("hi-contrast-bw"), "{bases:?}");

    let found =
        &metas.iter().find(|m| m[1]["recipe"]["look"]["base"] == "negative-film").unwrap()[1]["recipe"];
    let saved = desk.ask(
        "recipe.save",
        json!({ "recipe": { "name": "Harbour", "look": found["look"], "beside": found["beside"] } }),
    );
    let text = desk
        .ask("recipe.text", json!({ "name": "Harbour", "look": found["look"], "beside": found["beside"] }));
    let back = desk.ask("recipe.read", json!({ "text": text }));
    assert_eq!(back["look"], found["look"]);
    assert_eq!(back["beside"]["shiftAmber"], 4);

    // Still there the next time the app starts.
    let again = open_in(desk.dir.path(), &desk.events);
    let hello = again.handle("hello", json!({})).unwrap();
    assert_eq!(hello["recipes"], json!([saved]));
}

#[test]
fn pictures_are_there_for_every_shot() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    let session = &card["session"];
    for n in numbers(&card["shots"], |_| true) {
        let small = desk.app.picture(&format!("small/{session}/{n}")).unwrap();
        let (w, h) = gr_desk_core::photo::jpeg_size(&small.bytes).unwrap();
        assert_eq!(w.max(h), 720);
    }
    let full = desk.app.picture(&format!("full/{session}/0")).unwrap();
    assert!(gr_desk_core::photo::jpeg_size(&full.bytes).unwrap().1 >= 1300);
    for wrong in ["small/999/0", "full/1/9999", "small", "reference", "sample/9", "../../etc/passwd", ""] {
        assert!(desk.app.picture(wrong).is_none(), "{wrong}");
    }
    assert!(desk.app.picture("sample/0").is_some());
}

#[test]
fn a_reference_photo_is_kept_with_its_look() {
    let desk = Desk::new();
    let sources = desk.ask("demo.start", json!({}));
    let card = desk.ask("open", json!({ "id": sources[1]["id"] }));
    let settings = desk.ask("reference", json!({ "session": card["session"], "shot": 0 }));
    assert_eq!(settings["reference"]["base"], "positive-film");
    assert!(desk.app.picture("reference").is_some());
    let settings = desk.ask("reference", json!({}));
    assert_eq!((&settings["hasReference"], &settings["reference"]), (&json!(false), &json!(null)));
}
