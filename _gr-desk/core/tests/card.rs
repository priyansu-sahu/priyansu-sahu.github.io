//! The app on a card that is really mounted. Not run by default, because it
//! needs one that may be written to and emptied:
//!
//!     GR_DESK_TEST_CARD=/Volumes/GRCARD cargo test --test card -- --ignored
//!
//! The continuous build makes one from a disk image.

use gr_desk_core::app::{App, NoCameras};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn app(dir: &Path) -> Arc<App> {
    App::new(dir.to_path_buf(), Box::new(NoCameras), Box::new(|_| {})).unwrap()
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let there = to.join(e.file_name());
        if e.path().is_dir() {
            copy(&e.path(), &there);
        } else {
            std::fs::copy(e.path(), there).unwrap();
        }
    }
}

#[test]
#[ignore = "needs a mounted card to write to"]
fn a_mounted_card_is_found_read_emptied_and_ejected() {
    let card = PathBuf::from(std::env::var_os("GR_DESK_TEST_CARD").expect("GR_DESK_TEST_CARD"));
    assert!(!card.join("DCIM").exists(), "this card has photos on it");
    let dir = tempfile::tempdir().unwrap();
    app(&dir.path().join("demo")).handle("demo.start", json!({})).unwrap();
    copy(&dir.path().join("demo/demo/card/DCIM"), &card.join("DCIM"));

    let app = app(&dir.path().join("app"));
    let ask = |name: &str, args: Value| app.handle(name, args).unwrap_or_else(|e| panic!("{name}: {e}"));
    let found = |sources: Value| -> Option<Value> {
        let place = card.display().to_string();
        sources.as_array().unwrap().iter().find(|s| s["place"] == place.as_str()).cloned()
    };
    let source = found(ask("sources", json!({}))).expect("the card is among the sources");
    println!("{source}");
    assert_eq!((&source["kind"], &source["removal"]), (&json!("card"), &json!("forever")));
    assert_eq!(source["name"], "GRCARD");
    assert!(source["free"].as_u64().unwrap() > 0);

    let open = ask("open", json!({ "id": source["id"] }));
    let shots = open["shots"].as_array().unwrap().clone();
    assert!(shots.len() > 30, "{} shots", shots.len());
    let session = &open["session"];
    let number = |s: &Value| s["n"].as_u64().unwrap();
    for s in shots.iter().take(6) {
        assert!(app.picture(&format!("small/{session}/{}", number(s))).is_some());
    }
    let path = |s: &Value, ending: &str| {
        card.join("DCIM")
            .join(s["folder"].as_str().unwrap())
            .join(format!("{}.{ending}", s["stem"].as_str().unwrap()))
    };

    // Two go, the second is protected the way the camera does it.
    let (gone, kept) = (&shots[1], &shots[2]);
    let lock = |on: bool| {
        #[cfg(not(target_os = "macos"))]
        {
            let mut p = std::fs::metadata(path(kept, "JPG")).unwrap().permissions();
            #[allow(clippy::permissions_set_readonly_false)]
            p.set_readonly(on);
            std::fs::set_permissions(path(kept, "JPG"), p).unwrap();
        }
        #[cfg(target_os = "macos")]
        assert!(std::process::Command::new("chflags")
            .arg(if on { "uchg" } else { "nouchg" })
            .arg(path(kept, "JPG"))
            .status()
            .unwrap()
            .success());
    };
    lock(true);
    let done = ask(
        "remove",
        json!({ "session": session, "shots": [number(gone), number(kept)], "kinds": ["jpeg", "raw", "movie"] }),
    );
    println!("{done}");
    assert!(!path(gone, "JPG").exists() && !path(gone, "DNG").exists());
    assert!(path(kept, "JPG").exists());
    assert_eq!(done["failed"].as_array().unwrap().len(), 1);
    assert!(done["failed"][0]["why"].as_str().unwrap().contains("protected"));
    lock(false);
    ask("remove", json!({ "session": session, "shots": [number(kept)], "kinds": ["jpeg", "raw", "movie"] }));
    assert!(!path(kept, "JPG").exists());

    if cfg!(target_os = "macos") {
        ask("eject", json!({ "session": session }));
        assert!(found(ask("sources", json!({}))).is_none(), "it can be taken out");
        assert!(!card.exists());
    }
}
