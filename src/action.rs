//! `unsnag action`: what the GitHub Action does. It runs Unsnag, and puts new fixes into a pull request.

use crate::cli::print;
use crate::json;
use pacenote::{Error, Result, js};
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs, process};
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};

const COMMANDS: [(&str, &[&str]); 3] = [("check", &["check"]), ("fix", &["check", "--fix"]), ("scan", &["scan"])];
const TITLE: &str = "New fixes for AI agents";

/// An empty variable is the same as none.
fn var(name: &str) -> String {
    env::var_os(name).unwrap_or_default().to_string_lossy().into_owned()
}

fn append(file: &str, text: &str) -> Result<()> {
    if file.is_empty() {
        return Ok(());
    }
    Ok(fs::OpenOptions::new().append(true).create(true).open(file)?.write_all(text.as_bytes())?)
}

fn output(name: &str, value: &str) -> Result<()> {
    append(&var("GITHUB_OUTPUT"), &format!("{name}={value}\n"))
}

/// Options as somebody would type them, without a shell.
fn words(text: &str) -> Vec<String> {
    let word = js::re(r#""([^"]*)"|'([^']*)'|(\S+)"#, "g");
    word.captures_iter(text).filter_map(|m| (1..4).find_map(|i| m.get(i))).map(|m| m.as_str().into()).collect()
}

/// For the log, which shows everything as it is
fn plain(md: &str) -> String {
    let signs = js::re("</?pre>|&(lt|gt|quot|#39|amp);", "g");
    let sign = |m: &regex::Captures| match m.get(1).map(|c| c.as_str()) {
        Some("lt") => "<",
        Some("gt") => ">",
        Some("quot") => "\"",
        Some("#39") => "'",
        Some(_) => "&",
        None => "",
    };
    signs.replace_all(md, sign).into_owned()
}

/// A folder for the files in between. GitHub empties its own folder for these after every job.
struct Folder {
    path: PathBuf,
    keep: bool,
}

impl Folder {
    fn new() -> Result<Folder> {
        let given = var("RUNNER_TEMP");
        let keep = !given.is_empty();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let name = format!("unsnag-action-{}-{now:x}", process::id());
        let path = if keep { PathBuf::from(given) } else { env::temp_dir() }.join(name);
        #[cfg_attr(windows, allow(unused_mut))]
        let mut new = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut new, 0o700);
        new.create(&path)?;
        Ok(Folder { path, keep })
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        if !self.keep {
            _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// Starts Unsnag. The website under test is started by it, and has no business with the token or with the key.
fn start(cwd: &Path, args: &[String], summary: &Path) -> Result<Child> {
    let mut run = Command::new(env::current_exe()?);
    run.args(args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).kill_on_drop(true);
    run.env_remove("UNSNAG_TOKEN").env_remove("UNSNAG_ANTHROPIC_API_KEY").env("GITHUB_STEP_SUMMARY", summary);
    let key = var("UNSNAG_ANTHROPIC_API_KEY");
    if !key.is_empty() {
        run.env("ANTHROPIC_API_KEY", key).env("UNSNAG_KEEPS", "ANTHROPIC_API_KEY");
    }
    Ok(run.spawn()?)
}

/// Waits for its end, and hands on when GitHub wants to stop the job. Returns the exit code and what it has printed.
async fn finish(mut child: Child) -> Result<(u8, String)> {
    let mut out = Vec::new();
    let mut pipe = child.stdout.take().ok_or_else(|| Error::new("There is no output."))?;
    let id = child.id();
    let read = pipe.read_to_end(&mut out);
    tokio::select! {
        done = read => { done?; }
        () = pass_on(id) => {}
    }
    let code = tokio::select! {
        code = child.wait() => code?.code(),
        () = pass_on(id) => None,
    };
    Ok((code.map_or(130, |c| c as u8), String::from_utf8_lossy(&out).into_owned()))
}

/// Gives the signals that come in to the program that does the work. Never ends.
async fn pass_on(id: Option<u32>) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        if let (Ok(mut int), Ok(mut term), Some(id)) = (signal(SignalKind::interrupt()), signal(SignalKind::terminate()), id) {
            loop {
                let which = tokio::select! { _ = int.recv() => libc::SIGINT, _ = term.recv() => libc::SIGTERM };
                // SAFETY: only sends a signal, to a child that has not been waited for yet.
                unsafe { libc::kill(id as libc::pid_t, which) };
            }
        }
    }
    _ = id;
    std::future::pending().await
}

/// Runs a program and returns what it prints. What it complains about goes to the log.
fn call(program: &str, args: &[&str], cwd: &Path, token: Option<&str>) -> Result<String> {
    let mut run = process::Command::new(program);
    run.args(args).current_dir(cwd).stdin(Stdio::null()).stderr(Stdio::inherit());
    if let Some(token) = token {
        run.env_remove("UNSNAG_TOKEN").env_remove("UNSNAG_ANTHROPIC_API_KEY").env("GH_TOKEN", token);
    }
    let done = run.output()?;
    if !done.status.success() {
        return Err(Error::new(format!("{program} {} did not work.", args.first().unwrap_or(&""))));
    }
    Ok(js::trim(&String::from_utf8_lossy(&done.stdout)).to_string())
}

/// What `propose` needs to know
struct New<'a> {
    cwd: &'a Path,
    folder: &'a Path,
    /// the summary of the run
    text: &'a str,
    fixed: &'a Value,
}

impl New<'_> {
    fn git(&self, args: &[&str]) -> Result<String> {
        call("git", args, self.cwd, None)
    }
    fn gh(&self, args: &[&str]) -> Result<String> {
        let own = var("UNSNAG_TOKEN");
        call("gh", args, self.cwd, Some(&if own.is_empty() { var("GH_TOKEN") } else { own }))
    }

    /// The text of the pull request
    fn body(&self) -> String {
        let number = |side: &str, what: &str| json::said(self.fixed[side].get(what));
        let run = match var("GITHUB_RUN_ID") {
            id if id.is_empty() => id,
            id => format!("{}/{}/actions/runs/{id}", var("GITHUB_SERVER_URL"), var("GITHUB_REPOSITORY")),
        };
        let last = self.text.rfind("### Unsnag").map_or(self.text, |i| &self.text[i..]);
        let signs = js::re(r"[\\`*_\[\]<>|~@#]", "g");
        let still = self.fixed["still"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let still: Vec<_> = still.map(|s| signs.replace_all(s, " ").into_owned()).collect();
        let still = if still.is_empty() { String::new() } else { format!(" **Still not working: {}**", still.join(", ")) };
        let run = if run.is_empty() { run } else { format!(" The report shows every step, it is at the bottom of [this run]({run}).") };
        format!(
            "{} of {} tries work with these fixes, {} without any.{still}\n\n{last}\n\nPeople see no difference: a fix only sets hidden names, roles and states.{run}\n",
            number("after", "ok"),
            number("after", "tries"),
            number("before", "ok")
        )
    }

    fn push(&self, branch: &str) -> Result<()> {
        let files = [&self.fixed["files"]["patch"], &self.fixed["files"]["script"]].map(|f| f.as_str().unwrap_or_default());
        self.git(&["switch", "--quiet", "-C", branch])?;
        self.git(&["add", "--", files[0], files[1]])?;
        let who = ["-c", "user.name=github-actions[bot]", "-c", "user.email=41898282+github-actions[bot]@users.noreply.github.com"];
        self.git(&[&who[..], &["commit", "--quiet", "-m", TITLE, "--", files[0], files[1]]].concat())?;
        self.git(&["push", "--quiet", "--force", "origin", &format!("HEAD:refs/heads/{branch}")])?;
        Ok(())
    }

    /// Opens a pull request, or brings the open one up to date. Returns its address.
    fn request(&self, branch: &str, base: &str, body: &str) -> Result<String> {
        let open: Value = serde_json::from_str(&self.gh(&["pr", "list", "--head", branch, "--state", "open", "--json", "url"])?)?;
        if let Some(url) = open[0]["url"].as_str() {
            self.gh(&["pr", "edit", url, "--body-file", body])?;
            print(&format!("\n{url} is up to date."));
            return Ok(url.into());
        }
        let said = self.gh(&["pr", "create", "--head", branch, "--base", base, "--title", TITLE, "--body-file", body])?;
        let url = said.rsplit('\n').next().unwrap_or_default();
        print(&format!("\n{url}"));
        Ok(url.into())
    }

    /// Pushes the new fixes to a branch and proposes them.
    fn propose(&self) -> Result<String> {
        let branch = Some(var("UNSNAG_BRANCH")).filter(|b| !b.is_empty()).unwrap_or_else(|| "unsnag/fixes".into());
        let name = var("GITHUB_REF_NAME");
        let base =
            if var("GITHUB_REF_TYPE") == "tag" || name.is_empty() { self.git(&["rev-parse", "--abbrev-ref", "HEAD"])? } else { name };
        if base == branch {
            return Err(Error::new(format!("This runs on {branch}, the branch for the new fixes. Start it on another one.")));
        }
        let body = self.folder.join("body.md");
        fs::write(&body, self.body())?;
        self.push(&branch).map_err(|_| {
            Error::new(format!("The fixes could not be pushed to {branch}. The job needs \"permissions: contents: write\"."))
        })?;
        self.request(&branch, &base, &body.to_string_lossy()).map_err(|_| Error::new(format!("The fixes are on the branch {branch}, but the pull request could not be opened. The job needs \"permissions: pull-requests: write\", and under Settings, Actions, General, GitHub Actions must be allowed to create pull requests.")))
    }
}

async fn work() -> Result<u8> {
    let given = var("UNSNAG_DIRECTORY");
    let cwd = crate::report::resolve(if given.is_empty() { "." } else { &given });
    if !cwd.exists() {
        return Err(Error::new(format!("There is no folder {given}.")));
    }
    let command = Some(var("UNSNAG_COMMAND")).filter(|c| !c.is_empty()).unwrap_or_else(|| "check".into());
    let mut command = js::trim(&command);
    if !COMMANDS.iter().any(|c| c.0 == command) {
        return Err(Error::new(format!("\"command\" can be {}, not \"{command}\".", COMMANDS.map(|c| c.0).join(", "))));
    }
    // A pull request has a branch of its own already.
    if command == "fix" && var("GITHUB_EVENT_NAME").starts_with("pull_request") {
        print("On a pull request, fix only checks.");
        command = "check";
    }
    let mut args: Vec<String> = COMMANDS.iter().filter(|c| c.0 == command).flat_map(|c| c.1).map(|w| w.to_string()).collect();
    args.extend(words(&var("UNSNAG_ARGS")));
    args.push("--json".into());

    let folder = Folder::new()?;
    let summary = folder.path.join("summary.md");
    fs::write(&summary, "")?;
    let (code, out) = finish(start(&cwd, &args, &summary)?).await?;
    let text = fs::read_to_string(&summary)?;
    let text = js::trim(&text);
    if !text.is_empty() {
        print(&format!("\n{}", plain(text)));
        append(&var("GITHUB_STEP_SUMMARY"), &format!("{text}\n"))?;
    }
    // Without a result it could not be done. The reason is in the log.
    let r: Value = serde_json::from_str(&out).unwrap_or_default();
    if code > 1 {
        return Ok(code);
    }
    let fixed = &r["fixed"];
    if let Some(report) = fixed["files"]["report"].as_str() {
        output("report", &Path::new(report).parent().unwrap_or(Path::new("/")).to_string_lossy())?;
    }
    if fixed["changed"] == true {
        output("pull-request", &New { cwd: &cwd, folder: &folder.path, text, fixed }.propose()?)?;
    }
    Ok(code)
}

/// Does all of it and returns the exit code. What went wrong is written so that GitHub shows it on the page of the run.
pub async fn action() -> u8 {
    work().await.unwrap_or_else(|e| {
        print(&format!("::error title=Unsnag::{}", e.text.replace('%', "%25").replace("\r\n", "%0A").replace('\n', "%0A")));
        2
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_split_as_a_shell_would() {
        assert_eq!(words(r#"--max 20  --task "send a letter" 'a "b"' c"d"#), ["--max", "20", "--task", "send a letter", "a \"b\"", "c\"d"]);
        assert!(words("").is_empty());
    }

    #[test]
    fn the_log_gets_plain_text() {
        assert_eq!(plain("<pre>\n&lt;b&gt; &amp;lt; &quot;x&#39;\n</pre>"), "\n<b> &lt; \"x'\n");
    }
}
