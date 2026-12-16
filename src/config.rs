//! The config file, `~/.config/lazytop/config.toml`. It holds the theme.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use toml_edit::{DocumentMut, value};

use crate::theme::{self, Palette, ROSE_PINE, THEMES};

const THEME: &str = "theme";

/// Where the config file is: under `$XDG_CONFIG_HOME`, or under `~/.config`.
pub fn path() -> Option<PathBuf> {
    let folder = |name| std::env::var_os(name).filter(|value| !value.is_empty());
    folder("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| folder("HOME").map(|home| Path::new(&home).join(".config")))
        .map(|config| config.join("lazytop").join("config.toml"))
}

/// The theme that the file at `path` names, or the default one when there is no file.
pub fn load(path: &Path) -> io::Result<&'static Palette> {
    let file = read(path)?;
    let Some(theme) = file.get(THEME) else {
        return Ok(&ROSE_PINE);
    };
    theme.as_str().and_then(theme::named).ok_or_else(|| {
        let names = THEMES.map(|theme| theme.name).join(", ");
        invalid(path, format!("the theme must be one of {names}"))
    })
}

/// Writes the name of `theme` to the file at `path`, and keeps the comments of the file.
pub fn save(path: &Path, theme: &Palette) -> io::Result<()> {
    let mut file = read(path)?;
    file[THEME] = value(theme.name);
    // A rename onto a link would replace the link, so the write goes to the file it names.
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let part = path.with_extension("toml.tmp");
    let written = std::fs::File::create(&part).and_then(|mut part| {
        part.write_all(file.to_string().as_bytes())?;
        part.sync_all()
    });
    let moved = written.and_then(|()| std::fs::rename(&part, &path));
    if moved.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    moved
}

fn read(path: &Path) -> io::Result<DocumentMut> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(io::Error::new(e.kind(), format!("{}: {e}", path.display()))),
    };
    let file: DocumentMut = text.parse().map_err(|e| invalid(path, e))?;
    if let Some((key, _)) = file.iter().find(|(key, _)| *key != THEME) {
        return Err(invalid(path, format!("unknown key `{key}`")));
    }
    Ok(file)
}

fn invalid(path: &Path, reason: impl std::fmt::Display) -> io::Error {
    let text = format!("{}: {reason}", path.display());
    io::Error::new(io::ErrorKind::InvalidData, text)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::theme::{NORD, TOKYO_NIGHT};

    /// A folder of its own for each test, removed at the end.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let name = format!(
                "lazytop-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let folder = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        fn config(&self) -> PathBuf {
            self.0.join("lazytop").join("config.toml")
        }

        fn write(&self, text: &str) -> PathBuf {
            let path = self.config();
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_saved_theme_loads_at_the_next_start() {
        let folder = Folder::new();
        let path = folder.config();
        assert_eq!(load(&path).unwrap(), &ROSE_PINE);
        for theme in [&NORD, &TOKYO_NIGHT] {
            save(&path, theme).unwrap();
            assert_eq!(load(&path).unwrap(), theme);
        }
        let files = std::fs::read_dir(path.parent().unwrap()).unwrap();
        assert_eq!(files.count(), 1, "the part file stays");
    }

    #[test]
    fn a_save_keeps_the_comments() {
        let folder = Folder::new();
        let path = folder.write("# my colours\ntheme = \"rose-pine\"\n# the end\n");
        save(&path, &NORD).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# my colours\ntheme = \"nord\"\n# the end\n"
        );
    }

    #[test]
    fn a_save_through_a_link_keeps_the_link() {
        let folder = Folder::new();
        let path = folder.write("");
        let target = folder.0.join("dotfiles.toml");
        std::fs::rename(&path, &target).unwrap();
        std::os::unix::fs::symlink(&target, &path).unwrap();
        save(&path, &NORD).unwrap();
        assert!(path.is_symlink());
        assert_eq!(load(&target).unwrap(), &NORD);
    }

    #[test]
    fn a_file_with_a_mistake_names_it_and_a_save_leaves_it_alone() {
        let folder = Folder::new();
        for (text, reason) in [
            ("theme = \"dracula\"", "one of rose-pine, catppuccin-mocha"),
            ("theme = 3", "one of rose-pine"),
            ("colour = \"nord\"", "unknown key `colour`"),
            ("theme = ", "config.toml"),
        ] {
            let path = folder.write(text);
            let error = load(&path).unwrap_err().to_string();
            assert!(error.contains(reason), "{error}");
        }
        let path = folder.write("theme = ");
        assert!(save(&path, &NORD).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "theme = ");
    }
}
