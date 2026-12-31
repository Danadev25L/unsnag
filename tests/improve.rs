//! All of it together, on the small shop: visitors try, the fixer writes, new visitors try again. The AIs follow a script.

mod folder;
mod shop;
mod site;

use folder::Folder;
use futures_util::future::BoxFuture;
use pacenote::ai::{Ai, Answer, Question};
use pacenote::engine::find_chrome;
use pacenote::{Error, js};
use serde_json::{Value, json};
use shop::{add, gift, goes, heart, more, save, tape, wrap, wrote};
use site::{Scripted, named};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use unsnag::config::{Config, complete};
use unsnag::improve::{Event, Make, On, Options, Outcome, Pictures, Round, check, improve};
use unsnag::patch::{Patch, checked};
use unsnag::report;
use unsnag::stats::Compared;

/// The shop with three tasks, and with these settings instead of the usual ones
fn config(other: Value) -> Config {
    let mut all = json!({ "serve": shop::SERVE, "model": "visitor", "fixer": "fixer", "judge": "judge", "tries": 2, "parallel": 8, "tasks": [save(), gift(), tape()] });
    all.as_object_mut().unwrap().extend(other.as_object().unwrap().clone());
    complete(&all, Path::new("."), false, "").unwrap()
}

/// All the AIs of one run
struct Minds {
    fixer: Arc<Scripted>,
    judge: Arc<Scripted>,
}

impl Minds {
    /// `fixer`: gets the question, returns the patch.
    fn new(fixer: impl Fn(&Question) -> Value + Send + Sync + 'static) -> Minds {
        Minds { fixer: named("fixer", fixer), judge: named("judge", |_| json!({ "wrong": [] })) }
    }

    async fn options(&self) -> Options {
        let (fixer, judge) = (self.fixer.clone(), self.judge.clone());
        let make: Make = Arc::new(move |name, _| match name {
            "fixer" => fixer.clone(),
            "judge" => judge.clone(),
            visitor => named(visitor, |q| json!(goes(&q.text))),
        });
        Options { make: Some(make), browser: Some(site::browser().await), pictures: Pictures::None, ..Options::default() }
    }
}

/// Keeps what is told, to look at it later
fn listen() -> (Option<On>, Arc<Mutex<Vec<Event>>>) {
    let events: Arc<Mutex<Vec<Event>>> = Arc::default();
    let kept = events.clone();
    (Some(Arc::new(move |e| kept.lock().unwrap().push(e))), events)
}

/// The name of an event, and in which phase it was
fn word(e: &Event) -> String {
    let name = format!("{e:?}").split([' ', '(']).next().unwrap_or_default().to_lowercase();
    match e {
        Event::Tour { phase, .. } | Event::Toured { phase, .. } | Event::Visit { phase, .. } => format!("{name} {phase}"),
        _ => name,
    }
}

/// How many worked, of how many, before and after
fn n(c: &Compared) -> [usize; 4] {
    [c.before.ok, c.before.tries, c.after.ok, c.after.tries]
}

#[test]
fn visitors_get_stuck_the_fixer_repairs_it_and_also_what_it_never_heard_of_works_afterwards() {
    site::run(async {
        let ai = Minds::new(|q| {
            if !q.text.starts_with("YOUR PATCH") {
                let mut cold = wrap();
                cold["set"]["aria-checked"] = json!("{is:.hot}");
                return json!({ "drop": [], "fixes": [wrote(&heart()), wrote(&cold), wrote(&more()), wrote(&add())] });
            }
            let wrong = js::re(r#"fix (\d+): aria-checked is "false" every single time"#, "").captures(&q.text).expect("what is wrong");
            json!({ "drop": [wrong[1].parse::<usize>().unwrap()], "fixes": [wrote(&wrap())] })
        });
        let (on, events) = listen();
        let r = improve(&config(json!({ "also": ["other"] })), Options { on, ..ai.options().await }).await.unwrap();
        assert_eq!((n(&r.all), n(r.hold.as_ref().unwrap()), n(&r.also[0].all)), ([0, 6, 6, 6], [0, 2, 2, 2], [0, 6, 6, 6]));
        assert!(r.all.chance < 0.05, "{}", r.all.chance);
        assert!(matches!(r.rounds[..], [Round { ok: 4, tries: 4, fixes: 4, kept: true, .. }]), "{:?}", r.rounds);
        let fix = |f: Value| r.fixes.iter().position(|x| x.find == f["find"]).unwrap_or_else(|| panic!("{f} is not there"));
        assert_eq!(r.fixes.len(), 4);
        assert_eq!(r.fixes[fix(wrap())].set["aria-checked"], "{is:.on}");
        assert_eq!(r.dropped, []);
        assert_eq!(json!(r.models), json!({ "visitor": "visitor", "fixer": "fixer", "judge": "judge" }));
        // Which fix was used how often. The one on the hearts by the two tries of "save".
        assert_eq!([heart(), wrap(), more(), add()].map(|f| r.named[fix(f)].used), [Some(2), Some(2), Some(2), Some(0)]);
        assert!(r.safe.pages >= 2 && r.safe.axe.after < r.safe.axe.before, "{:?}", r.safe);
        assert!(r.spent.calls > 30 && r.spent.cost > 0.03, "{:?}", r.spent);

        // The fixer was asked twice, and neither it nor the truth check ever heard of the task that was kept back.
        assert_eq!(ai.fixer.seen().len(), 2);
        let told: String = [ai.fixer.seen(), ai.judge.seen()].concat().iter().map(|q| format!("{}{}\n", q.system, q.text)).collect();
        assert!(told.contains("WANTED: Save the iron-on patch for later."));
        assert!(!told.contains("four rolls"));
        let (visits, happened): (Vec<_>, Vec<_>) = events.lock().unwrap().iter().map(word).partition(|w| w.starts_with("visit "));
        let want = [
            "tour before",
            "toured before",
            "probing",
            "probed",
            "writing",
            "checked",
            "repairing",
            "checked",
            "tour round 1",
            "toured round 1",
            "round",
            "safe",
            "tour after",
            "toured after",
            "tour before, other",
            "toured before, other",
            "tour after, other",
            "toured after, other",
        ];
        assert_eq!(happened, want);
        assert_eq!(visits.len(), 6 + 4 + 6 + 12);

        // What is written down can be read again, and nothing is lost or in another order.
        let text = unsnag::json::text(&r);
        let again: Outcome = serde_json::from_str(&text).unwrap();
        assert_eq!(unsnag::json::text(&again), text);

        // The files that come out of it work: next time nothing has to be written any more.
        let dir = Folder::new("improve");
        let place = config(json!({ "patch": dir.at("unsnag.patch.json"), "out": dir.at("out") }));
        let files = report::save(&r, &place).await.unwrap();
        let patch = checked(&serde_json::from_str(&std::fs::read_to_string(&files.patch).unwrap()).unwrap()).unwrap();
        let proof = patch.proof.clone().unwrap();
        assert_eq!(json!(proof.tasks), json!({ "save": ["0/2", "2/2"], "gift": ["0/2", "2/2"], "tape": ["0/2", "2/2"] }));
        let next = Minds::new(|_| panic!("nobody has to write anything"));
        let once = config(json!({ "tries": 1 }));
        let again = improve(&once, Options { fixes: patch.fixes.clone(), ..next.options().await }).await.unwrap();
        assert_eq!((n(&again.all), again.rounds.len(), again.fixes.len()), ([0, 3, 3, 3], 0, 4));

        // Looking after it, with and without the fixes, and when a page has changed.
        let fine = check(&config(json!({})), &patch, false, next.options().await).await.unwrap();
        let tasks: Vec<_> = fine.tasks.iter().map(|t| json!([t.task, t.ok, t.tries.len(), t.was, t.lost])).collect();
        assert_eq!(
            json!(tasks),
            json!([["save", true, 1, "2/2", false], ["gift", true, 1, "2/2", false], ["tape", true, 1, "2/2", false]])
        );
        assert_eq!((fine.rate, fine.stale.len()), (1.0, 0));
        // A fix that finds nothing does not mean that the page has changed. Its list may just be empty.
        let none = json!([{ "page": wrap()["page"], "find": ".not-there", "set": { "role": "button", "aria-label": "Remove" } }]);
        let empty = Patch { fixes: [patch.fixes.clone(), site::fixes(none)].concat(), ..patch.clone() };
        let one = config(json!({ "tries": 1, "tasks": [gift()] }));
        assert_eq!(check(&one, &empty, false, next.options().await).await.unwrap().stale, []);
        let bare = check(&config(json!({})), &patch, true, next.options().await).await.unwrap();
        assert_eq!(bare.tasks.iter().map(|t| (t.ok, t.tries.len(), t.lost)).collect::<Vec<_>>(), [(false, 2, true); 3]);
        assert!(bare.tasks[0].why.contains("nothing here says what it does"), "{}", bare.tasks[0].why);
        let mut moved = wrap();
        moved["find"] = json!(".switch");
        let old = Patch { fixes: site::fixes(json!([heart(), moved, more()])), ..patch.clone() };
        let changed = check(&once, &old, false, next.options().await).await.unwrap();
        assert_eq!(changed.tasks.iter().map(|t| t.ok).collect::<Vec<_>>(), [true, false, true]);
        assert_eq!(changed.stale.iter().map(|s| [s.fix.find.as_str(), &s.page]).collect::<Vec<_>>(), [[".switch", "/bag"]]);
    });
}

#[test]
fn fixes_that_do_not_help_are_not_kept_and_the_money_runs_out_in_time() {
    site::run(async {
        let ai = Minds::new(|q| {
            let mut other = heart();
            other["set"]["aria-label"] = json!("Heart of {text:h3}");
            json!({ "drop": [], "fixes": if q.text.starts_with("YOUR PATCH") { vec![] } else { vec![wrote(&other)] } })
        });
        let small = config(json!({ "tries": 1, "rounds": 1, "tasks": [save()] }));
        let r = improve(&small, ai.options().await).await.unwrap();
        assert_eq!((r.rounds.iter().map(|x| x.kept).collect::<Vec<_>>(), r.fixes.len(), r.hold), (vec![false], 0, None));
        assert_eq!(r.after, r.before);
        let seen = ai.fixer.seen().len();
        let (on, events) = listen();
        let poor = improve(&Config { max_cost: 0.0001, ..small }, Options { on, ..ai.options().await }).await.unwrap();
        assert_eq!((poor.rounds.len(), ai.fixer.seen().len()), (0, seen));
        let said =
            events.lock().unwrap().iter().any(|e| matches!(e, Event::Note(n) if n == "No more rounds: more than $0.0001 are spent."));
        assert!(said, "{events:?}");
    });
}

/// Everybody else here hands over a browser. Pictures are compared if there is a Chrome.
#[test]
fn it_starts_the_browsers_it_needs_by_itself() {
    site::run(async {
        let ai = Minds::new(|q| {
            let first = !q.text.starts_with("YOUR PATCH");
            json!({ "drop": [], "fixes": if first { vec![wrote(&heart())] } else { vec![] } })
        });
        let one = Config { browser: Some(site::engine()), ..config(json!({ "tries": 1, "tasks": [save()] })) };
        let r = improve(&one, Options { browser: None, pictures: Pictures::Auto, ..ai.options().await }).await.unwrap();
        assert_eq!((n(&r.all), r.dropped.len(), r.safe.pictures), ([0, 1, 1, 1], 0, find_chrome().is_some()));
    });
}

#[test]
fn a_check_that_proves_nothing_and_a_site_that_remembers_are_found_before_the_numbers_are_wrong() {
    site::run(async {
        let ai = Minds::new(|_| json!({ "drop": [], "fixes": [] }));
        let mut always = save();
        always["done"] = json!({ "text": "Iron-on patch" });
        let e = improve(&config(json!({ "tasks": [always] })), ai.options().await).await.unwrap_err().to_string();
        let why = "The check of \"save\" is passed before anybody has done anything. It asks for something that is always true";
        assert!(e.contains(why), "{e}");
        // One copy for all: what the first visitor has saved is still there for the second.
        let shared = config(json!({ "keep": true, "tasks": [save()] }));
        let e = check(&shared, &site::fixes(json!([heart()])).into(), false, ai.options().await).await.unwrap_err().to_string();
        assert!(e.contains("The site keeps what visitors do: \"save\" is still done when the next one comes"), "{e}");
    });
}

/// Never answers, and only stops when it is told to
struct Slow;

impl Ai for Slow {
    fn model(&self) -> &str {
        "slow"
    }

    fn ask(&self, q: Question) -> BoxFuture<'_, pacenote::Result<Answer>> {
        Box::pin(async move {
            q.signal.expect("something to stop it with").cancelled().await;
            Err(Error::new("stopped"))
        })
    }
}

#[test]
fn who_stops_it_gets_out_at_once() {
    site::run(async {
        let stop = CancellationToken::new();
        let ai = Minds::new(|_| json!({}));
        let make: Make = Arc::new(|_, _| Arc::new(Slow));
        let o = Options { make: Some(make), signal: Some(stop.clone()), ..ai.options().await };
        let t0 = Instant::now();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1200)).await;
            stop.cancel();
        });
        assert!(improve(&config(json!({})), o).await.is_err());
        assert!(t0.elapsed() < Duration::from_secs(4), "{:?}", t0.elapsed());
    });
}
