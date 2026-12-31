//! Paths the way Node puts them together: `.` and `..` are worked out from the text alone, without a look at the disk.

use std::path::{Component, Path, PathBuf};

/// `path.normalize`, without a slash at the end. Nothing is `.`
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => _ = out.pop(),
                // There is nothing above the root.
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => out.push(".."),
            },
            _ => out.push(part),
        }
    }
    if out.as_os_str().is_empty() { PathBuf::from(".") } else { out }
}

/// The folder we are in
pub fn here() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))
}

/// `path.resolve(base, path)`: always a whole path. A `base` that is none is seen from the folder we are in.
pub fn resolve(base: impl AsRef<Path>, path: impl AsRef<Path>) -> PathBuf {
    plain(&here().join(base).join(path))
}

/// `path.join(a, b)`: other than in Rust, a `b` that begins with a slash still goes into `a`.
pub fn join(a: impl AsRef<Path>, b: impl AsRef<Path>) -> PathBuf {
    let inside: PathBuf = b.as_ref().components().filter(|c| !matches!(c, Component::RootDir | Component::Prefix(_))).collect();
    plain(&a.as_ref().join(inside))
}

/// `path.relative(from, to)`: how to get from one to the other. An empty path if both are the same.
pub fn relative(from: impl AsRef<Path>, to: impl AsRef<Path>) -> PathBuf {
    let (from, to) = (resolve("", from), resolve("", to));
    let (a, b): (Vec<_>, Vec<_>) = (from.components().collect(), to.components().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    a[same..].iter().map(|_| Component::ParentDir).chain(b[same..].iter().copied()).collect()
}

/// `path.dirname(path)` as a text: "one.html" is in "."
pub fn folder_of(path: &str) -> String {
    match Path::new(path).parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_string_lossy().into_owned(),
        Some(_) => ".".into(),
        None => if path.is_empty() { "." } else { path }.into(),
    }
}

/// `path.extname(path)`: ".html", or an empty text
pub fn ending(path: impl AsRef<Path>) -> String {
    let path = path.as_ref().to_string_lossy().into_owned();
    let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
    match name.rfind('.') {
        // ".env" has no ending, and neither has ".."
        Some(at) if at > 0 && name != ".." => name[at..].into(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn like_node() {
        let text = |p: PathBuf| p.to_string_lossy().into_owned();
        assert_eq!(text(resolve("/a/b", "../c/./d")), "/a/c/d");
        assert_eq!(text(resolve("/a", "/b/")), "/b");
        assert_eq!(text(resolve("/a", "../../..")), "/");
        assert_eq!(text(join("/a/host", "/../out.html")), "/a/out.html");
        assert_eq!(text(join("./built", "dist")), "built/dist");
        assert_eq!(text(join(".", ".")), ".");
        assert_eq!(text(join("..", "../x")), "../../x");
        assert_eq!(text(relative("/a/b", "/a/c/d")), "../c/d");
        assert_eq!(text(relative("/a", "/a")), "");
        assert_eq!(text(relative("/a", "/a/b.html")), "b.html");
        assert_eq!(["one.html", "a/b.html", "/x.html", "/"].map(folder_of), [".", "a", "/", "/"]);
        assert_eq!(["/a/b.HTML", "/.env", "/a.b/c", "x.tar.gz", "/a..", "/.."].map(ending), [".HTML", "", "", ".gz", ".", ""]);
    }
}
