//! The recipes someone has kept.

use super::store;
use crate::recipe::{Beside, Look};
use serde::{Deserialize, Serialize};
use std::io;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recipe {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub look: Look,
    #[serde(default)]
    pub beside: Beside,
    #[serde(default)]
    pub notes: String,
    /// Where it came from: a photo's name, "C1 on RICOH GR IV".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    #[serde(default)]
    pub changed: String,
}

/// The file on disk, and the format a recipe is shared in.
#[derive(Serialize, Deserialize)]
struct Shelf {
    format: String,
    version: u32,
    recipes: Vec<Recipe>,
}

const FORMAT: &str = "gr-desk-recipes";

pub struct Library {
    path: PathBuf,
    recipes: Vec<Recipe>,
}

impl Library {
    pub fn open(path: PathBuf) -> io::Result<Library> {
        let recipes = store::read_json::<Shelf>(&path)?.map_or_else(Vec::new, |s| s.recipes);
        Ok(Library { path, recipes })
    }

    pub fn all(&self) -> &[Recipe] {
        &self.recipes
    }

    fn save(&self) -> io::Result<()> {
        store::write_whole(&self.path, &to_file(&self.recipes))
    }

    /// Adds a recipe, or replaces the one with its id.
    pub fn put(&mut self, mut recipe: Recipe) -> io::Result<Recipe> {
        recipe.name = recipe.name.trim().to_string();
        if recipe.name.is_empty() {
            return Err(io::Error::other("A recipe needs a name."));
        }
        recipe.changed = super::now();
        match self.recipes.iter_mut().find(|r| !recipe.id.is_empty() && r.id == recipe.id) {
            Some(old) => *old = recipe.clone(),
            None => {
                if recipe.id.is_empty() {
                    recipe.id = self.new_id();
                }
                self.recipes.push(recipe.clone());
            }
        }
        self.save()?;
        Ok(recipe)
    }

    pub fn remove(&mut self, id: &str) -> io::Result<()> {
        self.recipes.retain(|r| r.id != id);
        self.save()
    }

    fn new_id(&self) -> String {
        let time = chrono::Local::now().timestamp_millis();
        (0..).map(|n| format!("r{:x}", time + n)).find(|id| self.recipes.iter().all(|r| r.id != *id)).unwrap()
    }
}

pub fn to_file(recipes: &[Recipe]) -> Vec<u8> {
    let shelf = Shelf { format: FORMAT.into(), version: 1, recipes: recipes.to_vec() };
    serde_json::to_vec_pretty(&shelf).expect("recipes are plain data")
}

/// Recipes from a file this app wrote. They come back without ids, so that
/// opening a friend's file never replaces one of your own.
pub fn from_file(bytes: &[u8]) -> Option<Vec<Recipe>> {
    let shelf: Shelf = serde_json::from_slice(bytes).ok()?;
    (shelf.format == FORMAT)
        .then(|| shelf.recipes.into_iter().map(|r| Recipe { id: String::new(), ..r }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipe::Base;

    fn recipe(name: &str) -> Recipe {
        Recipe {
            id: String::new(),
            name: name.into(),
            look: Look::factory(Base::PositiveFilm),
            beside: Beside { shift_amber: 2, ..Beside::default() },
            notes: "For grey days".into(),
            from: None,
            changed: String::new(),
        }
    }

    #[test]
    fn recipes_are_kept_changed_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recipes.json");
        let mut library = Library::open(path.clone()).unwrap();
        let first = library.put(recipe(" Overcast ")).unwrap();
        let second = library.put(recipe("Overcast")).unwrap();
        assert_eq!(first.name, "Overcast");
        assert_ne!(first.id, second.id);
        library.put(Recipe { name: "Drizzle".into(), ..first.clone() }).unwrap();
        library.remove(&second.id).unwrap();
        assert!(library.put(recipe("  ")).is_err());

        let library = Library::open(path).unwrap();
        assert_eq!(library.all().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Drizzle"]);
        assert_eq!(library.all()[0].beside.shift_amber, 2);
    }

    #[test]
    fn a_shared_file_reads_back_and_anything_else_does_not() {
        let mut r = recipe("Overcast");
        r.id = "r1".into();
        let back = from_file(&to_file(&[r.clone()])).unwrap();
        assert_eq!(back, [Recipe { id: String::new(), ..r }]);
        assert!(from_file(b"{\"format\":\"something\",\"version\":1,\"recipes\":[]}").is_none());
        assert!(from_file(b"\xFF\xD8").is_none());
    }

    #[test]
    fn a_hand_edited_recipe_is_completed() {
        let text = r#"{"format":"gr-desk-recipes","version":1,"recipes":[
            {"name":"Short","look":{"base":"vivid","values":{"saturation":2,"contrast":40}}}]}"#;
        let r = &from_file(text.as_bytes()).unwrap()[0];
        assert_eq!(r.look.values.len(), Base::Vivid.params().len());
        assert_eq!(r.look.get(crate::recipe::Param::Contrast), Some(1), "back to the factory value");
    }
}
