# From Rust

What the command line does with a website can also be done from your own program:

```toml
[dependencies]
unsnag = { git = "https://github.com/Danadev25L/unsnag", tag = "v2.0.0" }
tokio = { version = "1", features = ["full"] }
```

```rust
use unsnag::config::{Read, load_config};
use unsnag::improve::{Options, improve};
use unsnag::report::save;

#[tokio::main]
async fn main() -> unsnag::Result<()> {
    let config = load_config("unsnag.json", Read::default()).await?;
    let result = improve(&config, Options::default()).await?;
    println!("{} → {} of {}", result.all.before.ok, result.all.after.ok, result.all.after.tries);
    save(&result, &config).await?;
    Ok(())
}
```

The other examples here leave `main` out. What does something with a website is `async` and runs on [tokio](https://tokio.rs). What goes wrong comes back as an `unsnag::Error` with a sentence for people. `cargo doc --open` shows every type with all its fields.

The browser and the AIs come from [Pacenote](https://github.com/Danadev25L/pacenote), the library below. Some examples name it. For them, put it into your `Cargo.toml` as well, with the same tag as in the [Cargo.toml of Unsnag](../Cargo.toml).

## Overview

| Function | What it does | Asks an AI |
|---|---|---|
| [`config::load_config`, `config::complete`](#the-config) | read a config and fill in what is not set | no |
| [`improve::improve`](#improve) | the whole loop | yes |
| [`improve::check`](#check) | tries the tasks with a patch | yes |
| [`init::draft`](#draft) | writes tasks and proves them | yes |
| [`scan::scan`](#scan) | lists what is unclear | no |
| [`patch::build`, `patch::checked`, `patch::problem`](#the-patch) | work with a patch | no |
| [`proxy::serve`](#serve) | a website with the fixes in it | no |
| [`apply::apply`](#apply) | writes fixes into HTML files | no |
| [`report::save`, `html`, `markdown`, `briefly`, `state`](#the-result-as-files) | the result as files and texts | no |

## The config

**`load_config(file, Read { over, from, live })`** reads the file, checks it and puts in what is not set. `over` holds values that count more than the file. `from` is another place where the same website is. `live: true` allows a public address.

**`complete(&json, dir, live, file)`** does the same with JSON instead of a file. Paths are seen from `dir`. `file` is the name that stands in front of an error, `unsnag.json` if it is empty.

```rust
use serde_json::json;
use std::path::Path;
use unsnag::config::complete;

let settings = json!({
    "folder": "dist",
    "tasks": [{ "goal": "Find out when the shop opens.", "done": { "answer": "10" } }],
});
let config = complete(&settings, Path::new("."), false, "")?;
```

For a [scan](#scan), a place is enough: `Config { site: "http://localhost:3000".into(), ..Config::default() }`.

**`source::source(text, cwd)`** turns what people type for a website into a `Source` with an address, a folder or a command. **`source::guess(folder)`** looks how a project is started. **`source::try_out(&config)`** starts the website twice at the same time and gives `Tried { two, ms, why }`. If `two` is false, only one copy can run. **`config.minds()`** says which AI visits, writes and judges.

## improve

**`improve(&config, Options)`** is the whole loop. It gives a [result](#the-result). It writes no files, `save` does that.

| Option | What it is |
|---|---|
| `on` | a function that hears what is going on, see [events](#events) |
| `signal` | a `CancellationToken` from `tokio-util`. When it is cancelled, everything is put away and the call ends with an error |
| `fixes` | the fixes from last time, to go on with |
| `browser` | a browser from Pacenote that is open already. It stays open |
| `pictures` | `Pictures::Auto` compares pictures if there is a Chrome, `Pictures::None` does not, `Pictures::With(browser)` takes this one |
| `make` | makes the AI for a name. For tests, or for an AI of your own |

All of them can be left out with `..Options::default()`.

### The result

An `Outcome` has these parts:

| Part | What it is |
|---|---|
| `tasks`, `fixes` | the tasks, and the fixes that were kept |
| `before`, `after` | every single visit |
| `all` | `before` and `after` with `tries`, `ok`, `steps`, `cost` and more, `chance` and `tasks`. `chance` is how likely luck alone gives a result this good |
| `hold` | the same, only for the tasks that were kept back. `None` if there are none |
| `rounds` | `ok`, `tries`, `steps`, `fixes` and `kept` for every round |
| `named` | for every fix: how many elements it reaches, examples, and how many visits used it |
| `left` | how many kinds of things still have no name, for every kind of page |
| `dropped` | `fix` and `why` for what was thrown away |
| `places` | where visitors got stuck before |
| `proofs` | what the unclear things do when they are pressed |
| `safe` | `pages`, `pictures`, and `axe` with `before` and `after` |
| `also` | the same comparison for the other AIs |
| `models`, `site`, `date` | which AIs, which website, when |
| `spent`, `ms` | `calls`, `input`, `output` and `cost`, and the time |

## check

**`check(&config, &patch, bare, Options)`** tries every task with the fixes in the patch. A task that fails is tried again, up to `tries` times. `bare: true` tries without the fixes. The options are the same as for `improve`, without `fixes` and `pictures`.

```rust
use unsnag::improve::{Options, check};
use unsnag::patch::checked;

let file = std::fs::read_to_string("unsnag.patch.json")?;
let patch = checked(&serde_json::from_str(&file)?)?;
let result = check(&config, &patch, false, Options::default()).await?;
for t in result.tasks.iter().filter(|t| t.lost) {
    println!("{} does not work any more: {}", t.task, t.why);
}
```

- `tasks` holds `task`, `hold`, `tries`, `ok`, `steps`, `why`, `was` and `lost`. `was` is how it went when the fixes were made, such as `"3/3"`. `lost` means that it worked then and does not any more.
- `stale` holds `fix` and `page` for fixes that find nothing any more on a page they are made for, while more things have no name there than before.
- `rate` is the share of the tasks that work, from 0 to 1.

## draft

**`draft(&config, Options { count, pages, on, signal, browser, make })`** looks at the website and lets an AI write tasks. It gives a `Draft` with `tasks`, `dropped`, `pages` and `spent`, and only tasks that were really done once are in `tasks`. **`written(&settings, &tasks)`** makes the text of an `unsnag.json` from them.

```rust
use unsnag::init::{Options, draft, written};

let d = draft(&config, Options { count: 6, ..Options::default() }).await?;
let tasks: Vec<_> = d.tasks.iter().map(|t| t.raw().clone()).collect();
let mut settings = serde_json::Map::new();
settings.insert("folder".into(), "dist".into());
std::fs::write("unsnag.json", written(&settings, &tasks))?;
```

## scan

**`scan(&config, Quick { pages, fixes, browser, signal, say })`** needs only a place. With `fixes`, it looks at the website as it is with them.

```rust
use unsnag::config::Config;
use unsnag::scan::{Quick, scan};

let config = Config { site: "http://localhost:3000".into(), ..Config::default() };
let result = scan(&config, Quick::default()).await?;
println!("{} of {} are clear", result.clear, result.controls);
for f in &result.findings {
    println!("{} × {}: {}", f.count, f.find, f.what);
}
```

What the words in `what` mean is in `UNCLEAR`.

**`look(&browser, address, Walk)`** does it with a browser of yours. **`crawl(&browser, address, job, Walk)`** walks through a website link by link and calls `job` on every page:

```rust
use pacenote::engine::{Browser, Launch};
use unsnag::scan::{Walk, crawl};
use unsnag::view::things;

let browser = Browser::launch(Launch::default()).await?;
let walk = Walk { max: 5, ..Walk::default() };
for page in crawl(&browser, "http://localhost:3000", |page, _| async move { things(&page).await }, walk).await? {
    println!("{} has {} things to use", page.path, page.out.len());
}
browser.close().await;
```

## The patch

**`build(&fixes, made)`** makes the text of `unsnag.js`. `made` is a date such as `2027-01-31`, or an empty text.

**`checked(&json)`** gives a `Patch`, or an error if anything in it is not allowed. **`problem(&json)`** does it for one fix and gives the reason, or an empty text if it is fine:

```rust
use serde_json::json;
use unsnag::patch::problem;

let why = problem(&json!({ "find": ".buy", "set": { "aria-label": "Best offer" } }));
assert_eq!(why, r#"a label must not advertise ("Best offer")"#);
```

What may be set is in `ROLES`, `STATES` and `ATTRIBUTES`, see [What a fix can do](fixes.md).

**To bring the fixes along** to a website that does not have them, open it like this with Pacenote:

```rust
use pacenote::engine::Open;
use unsnag::patch::build;

let page = browser.new_page(Open { after: vec![build(&patch.fixes, "")], ..Open::default() }).await?;
```

With Playwright, `await context.addInitScript({ path: 'unsnag.js' })` does the same.

## serve

**`serve(address, script, port, on)`** puts a small server in front of a website and adds the script to every page. `script` is `always(text)`, or `fresh(file, say)`, which reads the patch again whenever the file has changed. `on` hears about every answer that did not come.

```rust
use std::sync::Arc;
use unsnag::patch::build;
use unsnag::proxy::{always, serve};

let script = always(build(&patch.fixes, ""));
let server = serve("http://localhost:3000", script, 0, Arc::new(|why| eprintln!("{why}"))).await?;
println!("With the fixes: {}", server.url);
server.close();
```

Port 0 means any that is free. Only this computer can use the server.

## apply

**`apply(folder, &fixes, &browser, write)`** writes fixes into HTML files. Without `write`, nothing is changed on the disk.

```rust
use std::path::Path;
use unsnag::apply::apply;

let done = apply(Path::new("dist"), &patch.fixes, &browser, false).await?;
for f in &done.files {
    for c in &f.changes {
        println!("{}, line {}: {}=\"{}\"", f.file, c.line, c.attr, c.now);
    }
}
```

`files` holds `file`, `changes` and `text`, where `text` is the new content. `left` are the fixes that need `unsnag.js`, `unused` the ones that fit nothing in these files, and `odd` the files that are not UTF-8.

## The result as files

**`save(&result, &config)`** writes the patch, `unsnag.js` and the folder with the report, and gives the paths: `patch`, `script`, `report`, `replays`, `list` and `result`.

For your own use there are the single parts. **`patch_of(&result)`** is the patch, **`html(&result, &Links::default())`** the report as a page, **`markdown(&result)`** the list for the source code, **`briefly(&result)`** only the numbers as JSON, and **`state(&result)`** a short text for the page of a run on GitHub. **`state_of_check`** makes the same from what `check` gives.

**`stats::compare(&before, &after)`** puts two lists of visits side by side. **`stats::chance(&tasks)`** works out how likely luck is, and **`report::odds(p)`** says it in words.

## Events

The function in `on` gets an `Event` for everything that happens. The command line prints its lines with it.

```rust
use std::sync::Arc;
use unsnag::improve::{Event, Options};

let options = Options {
    on: Some(Arc::new(|e| {
        if let Event::Visit { task, ok, steps, .. } = e {
            println!("{task}: {} after {steps} steps", if ok { "done" } else { "not done" });
        }
    })),
    ..Options::default()
};
```

| `Event::` | What it holds | When |
|---|---|---|
| `Note` | a text | something that people should know |
| `Tour` | `phase`, `tries`, `model` | visitors are sent |
| `Visit` | `phase`, `task`, `ok`, `why`, `steps` | one of them is done |
| `Toured` | `phase`, `ok`, `tries`, `steps` | all of them are done |
| `Probing`, `Probed` | `pages`, `controls` | unclear things are pressed |
| `Writing` | `pages` | the AI writes fixes for these kinds of pages |
| `Checked` | `fixes`, `notes`, `open` | fixes were tried. `notes` says what is wrong |
| `Repairing` | `notes` | the AI corrects them |
| `Round` | `round`, `kept`, `fixes` | a round is over |
| `Safe` | `pages`, `pictures`, `axe` | the last check of all pages |
| `Looked`, `Drafted`, `Tried` | `pages`, then `tasks` and `again`, then `task`, `ok` and `why` | only `draft`: pages read, tasks written, one task tried |

## Smaller parts

For your own experiments:

- **`App::new(config)`** makes copies of a website. `app.take().await?` gives a fresh one with its `url`, `copy.stop().await` puts it away, and `app.close().await` stops all of them.
- **`visit(Errand)`** sends one visitor through one task, see below.
- **`Crew::open(&config, &options)`** holds a browser, the copies and the AIs together. `crew.tour(Tour::new(phase, &tasks, tries))` sends all visitors. `crew.close()` puts everything away.
- **`view(&snap, max, part)`** is a page as text, the way the visitors see it. `VISITOR` is what they are told.

```rust
use pacenote::ai::{AiOptions, make_ai};
use pacenote::engine::{Browser, Launch};
use serde_json::json;
use unsnag::app::App;
use unsnag::config::{Config, Task};
use unsnag::visit::{Errand, visit};

let browser = Browser::launch(Launch::default()).await?;
let app = App::new(Config { site: "http://localhost:3000".into(), ..Config::default() });
let task = Task::from(json!({ "goal": "Find out when the shop opens.", "done": { "answer": "10" } }));
let visitor = make_ai("claude-haiku-5-5", AiOptions::default());
let judge = make_ai("claude-opus-5-6", AiOptions::default());

let v = visit(Errand::new(&browser, &app, &task, visitor, judge)).await?;
println!("{} after {} steps. {}", if v.ok { "Done" } else { "Not done" }, v.steps, v.why);

app.close().await;
browser.close().await;
```
