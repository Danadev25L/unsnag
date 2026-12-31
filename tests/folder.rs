//! A folder for a test that is gone afterwards.
#![allow(dead_code)]

use std::path::PathBuf;

pub struct Folder(pub PathBuf);

impl Folder {
    /// `name`: another one for every test
    pub fn new(name: &str) -> Folder {
        let at = std::env::temp_dir().join(format!("unsnag-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&at).unwrap();
        // The folder for this is a link on a Mac, and programs that are started there see the real one.
        Folder(at.canonicalize().unwrap())
    }

    /// Writes a file, `sub/file.html` too. Returns its full path.
    pub fn write(&self, name: &str, text: &str) -> String {
        let at = self.0.join(name);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, text).unwrap();
        at.to_string_lossy().into_owned()
    }

    /// The full path of something in it
    pub fn at(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
