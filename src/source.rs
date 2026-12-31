//! Where is the website? People say it in many ways: an address, a port, a folder, a command.

use crate::app::App;
use crate::config::Config;
use crate::{json, path};
use pacenote::{Error, Result, guard, js};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::LazyLock;
use std::time::Instant;

/// These take the port as --port. All others are told by the variable PORT.
static PORT: LazyLock<Regex> = LazyLock::new(|| {
    let names = "vite|vitest|astro|next|nuxt|nuxi|ng|webpack|react-router|remix|gatsby|docusaurus|storybook|vue-cli-service|parcel|vinxi|vitepress|vuepress|rsbuild|rspack|quasar|ember|eleventy|wrangler|hugo|jekyll";
    js::re(&format!(r"(^|[\s/&|;])({names})(\s|$)"), "")
});
static ADDRESS: LazyLock<Regex> = LazyLock::new(|| js::re(r"^https?:\/\/", "i"));
static PAGE: LazyLock<Regex> = LazyLock::new(|| js::re(r"\.html?$", "i"));
static PROGRAM: LazyLock<Regex> = LazyLock::new(|| js::re(r"\.[cm]?[jt]s$|\.py$|\.rb$|\.php$|\.go$", "i"));
static PYTHON: LazyLock<Regex> = LazyLock::new(|| js::re(r"\.py$", "i"));
static ENDING: LazyLock<Regex> = LazyLock::new(|| js::re(r"\.\w+$", ""));
static STARTS: LazyLock<Regex> = LazyLock::new(|| js::re(r"\.(sh|bat|cmd|exe)$", "i"));
static NUMBER: LazyLock<Regex> = LazyLock::new(|| js::re(r"^:?(\d{2,5})(\/|$)", ""));
static HOST: LazyLock<Regex> = LazyLock::new(|| js::re(r"^(localhost|\[[\da-f:.]+\]|[\w-]+(?:\.[\w-]+)+)(?::\d+)?([/?#]|$)", "i"));

/// Where a website is: either `site` (an address), or `folder` (with its files), or `serve` (the command that starts it).
/// As JSON it has only what is set, so it can be put into unsnag.json.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub site: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub folder: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub serve: String,
    /// folder for the command
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cwd: String,
}

#[derive(PartialEq)]
enum What {
    Folder,
    File,
    Nothing,
}

async fn what(path: impl AsRef<Path>) -> What {
    match tokio::fs::metadata(path).await {
        Ok(m) if m.is_dir() => What::Folder,
        Ok(_) => What::File,
        Err(_) => What::Nothing,
    }
}

/// How the project in this folder is started, as far as one can tell by looking.
pub async fn guess(folder: &Path) -> Option<Source> {
    let has = |name: &str| folder.join(name).symlink_metadata().is_ok();
    let package = tokio::fs::read(folder.join("package.json")).await.unwrap_or_default();
    let package = json::parse(&String::from_utf8_lossy(&package)).unwrap_or_default();
    let scripts = &package["scripts"];
    if let Some(name) = ["dev", "start", "serve", "preview"].into_iter().find(|n| json::truthy(scripts.get(n))) {
        let (run, more) = match () {
            _ if has("pnpm-lock.yaml") => ("pnpm run", ""),
            _ if has("yarn.lock") => ("yarn", ""),
            _ if has("bun.lock") || has("bun.lockb") => ("bun run", ""),
            _ => ("npm run", "-- "),
        };
        let port = if PORT.is_match(&json::said(scripts.get(name))) { format!(" {more}--port {{port}}") } else { String::new() };
        return Some(Source { serve: format!("{run} {name}{port}"), ..Default::default() });
    }
    for at in [".", "dist", "build", "out", "public", "_site", "docs"] {
        if what(folder.join(at).join("index.html")).await == What::File {
            return Some(Source { folder: at.into(), ..Default::default() });
        }
    }
    None
}

/// What somebody means who writes this. `cwd`: the folder that paths are seen from.
pub async fn source(text: &str, cwd: &Path) -> Result<Source> {
    let t = js::trim(text);
    let site = |site: String| Ok(Source { site, ..Default::default() });
    if ADDRESS.is_match(t) {
        return site(t.into());
    }
    let place = path::resolve(cwd, t);
    match what(&place).await {
        What::Folder => return project(t, &place, cwd).await,
        What::File => {
            if PAGE.is_match(t) {
                return Ok(Source { folder: path::folder_of(t), ..Default::default() });
            }
            if PROGRAM.is_match(t) {
                let with = if PYTHON.is_match(t) { "python3" } else { "node" };
                return Err(Error::new(format!(
                    r#"{t} is a program. Give the whole command that starts it, in quotes, such as "{with} {t}"."#
                )));
            }
            if ENDING.is_match(t) && !STARTS.is_match(t) {
                return Err(Error::new(format!("{t} is a file and no website.")));
            }
        }
        What::Nothing => {}
    }
    let one = !t.contains(js::is_space);
    if PAGE.is_match(t) && one {
        return Err(Error::new(format!("There is no file {t}.")));
    }
    if let Some(port) = NUMBER.captures(t) {
        let rest = port.get(1).map_or("", |m| &t[m.end()..]);
        return site(format!("http://localhost:{}{rest}", &port[1]));
    }
    if let Some(host) = HOST.captures(t).filter(|_| one) {
        let bare = host[1].strip_prefix('[').unwrap_or(&host[1]);
        let near = guard::is_private(bare.strip_suffix(']').unwrap_or(bare));
        return site(format!("{}://{t}", if near { "http" } else { "https" }));
    }
    Ok(Source { serve: t.into(), ..Default::default() })
}

/// The folder of a project is no website yet. It has to be started.
async fn project(t: &str, place: &Path, cwd: &Path) -> Result<Source> {
    let Some(g) = guess(place).await else {
        return Err(Error::new(format!(
            "There is no index.html in {t}, and no package.json that says how to start it. Give the command that starts your site, in quotes."
        )));
    };
    if !g.serve.is_empty() {
        let here = place == path::resolve("", cwd);
        return Ok(Source { serve: g.serve, cwd: if here { String::new() } else { t.into() }, ..Default::default() });
    }
    let folder = if g.folder == "." { t.into() } else { path::join(t, g.folder).to_string_lossy().into_owned() };
    Ok(Source { folder, ..Default::default() })
}

/// What came out when the site was started twice
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tried {
    /// visitors can have copies of their own
    pub two: bool,
    /// how long one needs to start
    pub ms: u64,
    pub why: String,
}

/// Starts the site twice at the same time, before any money is spent. Needs a config with `serve`.
pub async fn try_out(config: &Config) -> Result<Tried> {
    let app = App::new(Config { keep: false, ..config.clone() });
    let begun = Instant::now();
    let tried = async {
        let first = app.take().await?;
        let ms = begun.elapsed().as_millis() as u64;
        let second = app.take().await;
        let why = second.as_ref().err().map(ToString::to_string).unwrap_or_default();
        if let Ok(second) = second {
            second.stop().await;
        }
        first.stop().await;
        Ok(Tried { two: why.is_empty(), ms, why })
    };
    let tried = tried.await;
    app.close().await;
    tried
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use std::path::PathBuf;

    /// Writes some files into a folder of their own. It is removed at the end of the test.
    struct Files(PathBuf);

    impl Files {
        fn new(name: &str, list: &[(&str, &str)]) -> Files {
            let at = std::env::temp_dir().join(format!("unsnag-source-{name}-{}", std::process::id()));
            for (path, text) in list {
                let path = at.join(path);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, text).unwrap();
            }
            Files(at)
        }
    }

    impl Drop for Files {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[tokio::test]
    async fn how_a_project_is_started() {
        let package = |scripts: Value| json!({ "scripts": scripts }).to_string();
        let cases = [
            (package(json!({ "dev": "vite", "start": "node x" })), "", json!({ "serve": "npm run dev -- --port {port}" })),
            (package(json!({ "dev": "next dev" })), "pnpm-lock.yaml", json!({ "serve": "pnpm run dev --port {port}" })),
            (package(json!({ "dev": "astro dev" })), "yarn.lock", json!({ "serve": "yarn dev --port {port}" })),
            (package(json!({ "start": "node server.js" })), "bun.lock", json!({ "serve": "bun run start" })),
            // "invite" is not Vite.
            (package(json!({ "start": "node invite.js" })), "", json!({ "serve": "npm run start" })),
            (package(json!({ "test": "x" })), "dist/index.html", json!({ "folder": "dist" })),
            (String::new(), "index.html", json!({ "folder": "." })),
            ("{ broken".into(), "a.txt", json!(null)),
        ];
        for (i, (package, other, expected)) in cases.into_iter().enumerate() {
            let mut list = vec![("package.json", package.as_str())];
            if !other.is_empty() {
                list.push((other, ""));
            }
            let at = Files::new(&format!("g{i}"), &list);
            assert_eq!(json!(guess(&at.0).await), expected);
        }
    }

    #[tokio::test]
    async fn it_is_clear_what_is_meant() {
        let list = [
            ("site/index.html", ""),
            ("app/package.json", r#"{"scripts":{"dev":"vite"}}"#),
            ("built/dist/index.html", ""),
            ("empty/a.txt", ""),
            ("server.js", ""),
            ("main.py", ""),
            ("photo.png", ""),
            ("one.html", ""),
        ];
        let at = Files::new("src", &list);
        let cases = [
            ("https://shop.example/a?b=1", json!({ "site": "https://shop.example/a?b=1" })),
            ("shop.example/a", json!({ "site": "https://shop.example/a" })),
            ("localhost:3000", json!({ "site": "http://localhost:3000" })),
            ("192.168.1.5:80/x", json!({ "site": "http://192.168.1.5:80/x" })),
            ("[::1]:8080", json!({ "site": "http://[::1]:8080" })),
            ("3000", json!({ "site": "http://localhost:3000" })),
            (":3000/shop", json!({ "site": "http://localhost:3000/shop" })),
            ("site", json!({ "folder": "site" })),
            ("built", json!({ "folder": "built/dist" })),
            ("app", json!({ "serve": "npm run dev -- --port {port}", "cwd": "app" })),
            ("one.html", json!({ "folder": "." })),
            ("npm run dev", json!({ "serve": "npm run dev" })),
            ("python3 -m http.server {port}", json!({ "serve": "python3 -m http.server {port}" })),
        ];
        for (text, expected) in cases {
            assert_eq!(json!(source(text, &at.0).await.unwrap()), expected, "{text}");
        }
        let wrong = [
            ("empty", "no index.html in empty"),
            ("server.js", r#""node server.js""#),
            ("main.py", r#""python3 main.py""#),
            ("photo.png", "a file and no website"),
            ("two.html", "There is no file two.html"),
        ];
        for (text, why) in wrong {
            let said = source(text, &at.0).await.unwrap_err().to_string();
            assert!(said.contains(why), "{text}: {said}");
        }
    }
}
