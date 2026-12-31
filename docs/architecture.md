# How Unsnag is built

Unsnag is a loop around a website. AI visitors try real tasks. The places where they get stuck are looked into. A strong AI writes small hidden fixes for them, and new visitors show if it has become better.

This page is for people who want to change Unsnag, or who want to know exactly what it does. How to use it is in the [README](../README.md), and the reasons are in [Why it is built this way](decisions.md). The measured numbers on this page come from version 1, the one in JavaScript. [Version 2 writes the same](decisions.md#one-program-in-rust-not-a-javascript-package).

## The parts

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="img/parts-dark.svg">
  <img alt="The parts of Unsnag and what they hand to each other. Visits hand over kept pages and the places where visitors got stuck. The prober presses unclear things on copies and hands over what they do. The fixer writes fixes from all of this. The checks send wrong fixes back. What is left goes to new visitors, and the best fixes become unsnag.patch.json and unsnag.js. An AI that builds a website can send a visitor too, with unsnag mcp." src="img/parts-light.svg">
</picture>

Only five jobs ask an AI: visiting, writing fixes, checking if names are true, reading a result that has no exact check, and writing the tasks in `init`. All the rest is plain code. No answer of an AI is used before code or a visit has checked it.

The browser, the clicks, the waiting, the way to the different AIs and the work of `unsnag setup` come from Pacenote, the library that Unsnag is built on.

### A map of the files

The Rust code is in `src/`, and `cargo build` makes one program of it. Only what runs inside a website is JavaScript. It is in `js/`, one function in each file, and a few short pieces stand right where they are used. The program carries all of it in itself, and also axe-core, the demo shop and the look of the report. So nothing has to lie next to it.

| File | What it does |
|---|---|
| **To begin** | |
| `src/main.rs`, `src/cli.rs`, `src/args.rs` | the command line |
| `src/lib.rs` | the crate, for other programs |
| `src/config.rs` | reads `unsnag.json`, puts in what is not set, says what is wrong |
| `src/source.rs` | understands what people type for a website, and guesses how a project is started |
| `src/app.rs` | starts copies of the website, makes sure that none is left behind, and says where visitors may go |
| `src/static.rs` | shows a folder with finished files as a website |
| `src/init.rs` | lets an AI write the tasks, and proves each of them |
| `src/scan.rs` | walks through a website and lists what is unclear |
| `src/mcp.rs`, `src/setup.rs` | `unsnag mcp`, the server for AI programs that build websites, and `unsnag setup`, which connects them with it |
| **Visits** | |
| `src/visit.rs` | one visitor, one task, one copy |
| `src/view.rs` | what a visitor gets to see and is told |
| `src/judge.rs` | has it really worked? |
| `src/snags.rs` | finds the places where visitors got stuck, and tells a visit in a few lines |
| **Looking into it** | |
| `src/states.rs` | keeps pages as files and opens them again |
| `js/`, `src/inside.rs` | code that runs inside a page: keep it, shorten it, list what can be used, compare how it looks |
| `src/probe.rs` | presses what is unclear and writes down what happens |
| **Fixes** | |
| `src/fix.rs` | asks the AI for fixes, tries them on all pages, sends complaints back |
| `src/patch.rs` | what a fix may do, and how `unsnag.js` is made |
| `js/runtime.js` | the code in `unsnag.js` |
| `src/safe.rs` | does it look the same, and are there new accessibility mistakes? |
| **The whole** | |
| `src/improve.rs` | the rounds, what is kept, and `check` |
| `src/stats.rs` | before and after, and how likely luck is |
| `src/report.rs` | the report and all files a run writes |
| **Bringing it to a website** | |
| `src/proxy.rs` | `unsnag serve` |
| `src/apply.rs` | `unsnag apply` |
| `action.yml`, `src/action.rs` | the GitHub Action |
| **Around it** | |
| `src/web.rs` | a tiny web server on this computer, for folders, kept pages and `unsnag serve` |
| `src/json.rs`, `src/path.rs` | write JSON and put paths together exactly as version 1 did |
| `schema.json` | explains `unsnag.json` to editors |
| `src/shop.rs`, `demo/` | the small shop, also as `unsnag demo-shop` |
| `vendor/` | axe-core, unchanged, with its license |
| `tests/` | the tests. `fake.rs` answers instead of an AI, and `site.rs` has small websites. The ones called `golden` compare with what version 1 wrote. Those lines are about 200 MB and not in the repository |
| `ship/` | builds the program for five systems, and makes the install script and the packages |
| `docs/make.mjs` | draws the pictures, puts the numbers into these pages and makes the PDF. The drawing is in `pictures.mjs`, the PDF in `book.mjs`. This is JavaScript, and nothing of it is in the program |

## One run

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="img/loop-dark.svg">
  <img alt="One run as a thread. First all tasks are tried without fixes. Then come up to three rounds: press what is unclear, write fixes, check them, let new visitors try the open tasks. A round that is better is kept. At the end the best fixes are checked on all pages, and new visitors try all tasks for the final numbers." src="img/loop-light.svg">
</picture>

1. **Are the checks fair?** Every exact check is tried on an untouched copy. If it is passed there, the run stops, because it would prove nothing.
2. **Before.** Every task is tried without fixes, three times if nothing else is set. Every page a visitor sees is kept.
3. **The fixes from last time,** if there are any, are tried on the open tasks as well. The first round goes on from them.
4. **Rounds,** up to three. In each one, unclear things are pressed, fixes are written and checked, and new visitors try the open tasks with them. More tries that work are better. If the number is the same, fewer steps are better. Only a better round is kept. The next round goes on from the newest fixes either way, so that a bad idea can still be corrected.
5. **The last checks.** The best fixes are tried on all kept pages, now also on the pages of the tasks that were kept back. Whatever can be seen by people, or makes a new accessibility mistake, is thrown away.
6. **After.** New visitors try all tasks with the final fixes. These are the numbers in the report.
7. **Other AIs** from `also` try all tasks without and with the fixes.

The rounds stop early if every visit went well, if `maxCost` is used up, or if the AI has no better idea.

`unsnag check` is much shorter. It tries every task once with the fixes there are. Only what fails is tried again. Then it looks, without an AI, if a page has changed under the fixes: one of them finds nothing there any more, and more things have no name than before.

## The life of a page

Fixes have to be tried on many pages, again and again. Doing that on the running website would be slow, and it would never look the same twice. So every page a visitor sees is kept as one HTML file.

**What is kept.** The HTML as it is at this moment, with all styles inside. Fields keep what was typed, and tick boxes keep their tick. Scripts are taken out. Whatever listened to clicks gets a mark, so that it still counts as something to press. Names that came from Unsnag are taken off, so a kept page is always the page of the website itself. Password fields are emptied before that.

**When it is the same page.** The file gets a short number that is made from its content. A page that looks the same to ten visitors is there once. `/item/7` and `/item/9` are different pages of the same kind, `/item/*`. The kind is what fixes are written for.

**Opening it again.** A small server on this computer shows the files, each under a name of its own such as `s3.localhost`, up to eight side by side. The fixes are put in with the same `unsnag.js` that a real website gets. So what is checked is what will run. Looking at <!--= {safety.pages} -->30<!--/--> pages with and without the fixes takes <!--= {safety.look} -->0.6<!--/--> seconds.

**What does not work.** A page with more than 20,000 elements or 4 MB is not kept. What a script would do later cannot be seen in a file. That is why the prober also keeps the page after it has pressed something: most states, such as an open menu, are only there then.

This is the way of a page from the first visit to the checks:

```mermaid
sequenceDiagram
    participant V as Visitor
    participant W as Copy of the website
    participant K as Kept pages
    participant P as Prober
    participant F as Fixer and checks
    V->>W: opens /item/7
    W-->>V: the page
    V->>K: the page as one file, before every step
    V->>W: presses something, sees no change
    Note over K: the same page is only kept once
    P->>K: what is unclear on these pages?
    P->>W: goes the same way in a new copy, presses it twice
    P->>K: the page after that
    F->>K: opens the files with the fixes in them
    K-->>F: names, looks, mistakes
```

## The prober

A name can only be true if somebody knows what the thing does. So everything that is unclear on the kept pages is pressed, without an AI:

1. A new copy of the website is started, and the prober goes the way that a visitor took to this page. It only does so if the way has up to 6 steps, because long ways seldom lead to the same place twice.
2. It presses the thing, and writes down which page opens, what the page asks the server for, and which lines of the page are new, gone or different.
3. It presses it once more. If that takes everything back, it is a switch. If nothing more happens, it is a choice. If the thing is gone, it has removed something.

A link to another website is not opened. The prober only notes where it leads.

Two of a kind are pressed, which shows what is the same for all of them and what is not. There are up to 60 in one round. In the run with the demo shop, <!--= {shop.pressed.all} -->54<!--/--> things were pressed, and <!--= {shop.pressed.switches} -->13<!--/--> of them turned out to be switches. With `--live`, this step is left out, because a thing without a name could be the one that deletes something.

## The life of a fix

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="img/fix-dark.svg">
  <img alt="A fix goes through seven checks: is it allowed, does it find something, does the state follow, is the name true, does the page look the same, are there no new accessibility mistakes, does it help new visitors. What fails goes back to the AI up to two times and is then thrown away." src="img/fix-light.svg">
</picture>

The AI gets everything that is known in one question, or in a few if the pages are long: the shortened HTML of up to 14 kinds of pages, what a visitor reads there, what the prober found out, and the hardest visits told in a few lines. It answers with a list of fixes. Then code tries all of them on all kept pages:

| Check | What is looked at | Who decides |
|---|---|---|
| Is it allowed? | the list of what may be set, and the rules for names | code |
| Does it find something? | every fix on every kept page | code |
| Is it accepted there? | the rules inside the page, on every element | code |
| Does the state follow? | a state that is the same every single time is wrong | code |
| Is it for one task only? | a word that is in a task and nowhere on the website | code |
| Does it do anything? | later fixes may set the same thing on the same elements | code |
| Is it true? | up to three examples of what it does, next to what the prober saw | the judge |
| Does it look the same? | styles, boxes, rules that look at roles or names, the picture in Chrome | code |
| New accessibility mistakes? | axe-core with and without the fixes | code |

What is wrong goes back to the AI with the exact reason, for example:

```text
- fix 7: aria-pressed is "false" every single time, on 12 elements on 4 pages, also right after things were pressed. So "{is:.active}" does not follow what really happens
```

Together with the first complaints, the AI gets a list of what still has no name. It can repair its fixes two times. What is still wrong then is thrown away. If only a state is wrong, only the state goes and the name stays.

After that the fixes are allowed, true and invisible. If they help is another question, and only new visitors can answer it. See [One run](#one-run).

## Who gets to see what

If the one who writes the fixes knew the tests, good numbers would mean little. So everybody only gets what they need.

| | Visitor | Prober | Fixer | Truth check | Result check |
|---|---|---|---|---|---|
| What it is | small AI | code | strong AI | strong AI | code, or a strong AI for `see` |
| The goal of a task | its own | no | yes | no | yes |
| The page as text, with hidden names | yes | no | yes | no | no |
| The HTML | no | yes | shortened | one element at a time | no |
| What a press really does | no | finds it out | yes | yes | no |
| How visits went | only its own | the way to a page | yes, in short | no | only this one |
| The check of a task | no | no | no | no | yes |
| Tasks that are kept back | yes | no | no | no | yes |

- **The fixer** knows nothing about the tasks that are kept back: not their goals, not their visits, not their pages. It does get the reason why a visit to an open task failed, and this reason can quote the text or the script that the check was looking for.
- **The result check** goes by what people can read on the page. It does not see hidden names, so they cannot make a result look better. What the visitor says about its success counts for nothing.
- **The truth check** does not know what the fixes are for. It only compares a name with what happened.

## How the numbers stay fair

- **Every try begins at the same place.** Each visitor gets a fresh copy of the website, or a website that was put back. If something stays, the run stops.
- **A try only counts if it is done and the visitor knows it.** In <!--= {shop.unsure} -->8<!--/--> of the <!--= {shop.failed} -->23<!--/--> tries that failed in the demo shop without fixes, the task was done, but the visitor could not tell and went on or gave up. For a person who waits for an answer, that is no success.
- **An AI that does not answer** is not the fault of the website. This try does not count and is made again. After three such tries in a row, the run stops.
- **The final numbers come from new visits.** Whoever picks the best of three rounds also picks a bit of luck. So the visits by which the fixes were chosen are not in the result.
- **Some tasks are kept back,** and the report shows them on their own.
- **Luck is worked out.** If the fixes did nothing, it would make no difference which tries were made before and which after. So all ways to swap them within each task are counted, and the share that is at least as good as the real result is the chance that it was luck. For Nullboard, a real app, this is about 1 in <!--= {nullboard.oneIn} -->110<!--/-->. It is an exact permutation test, and it needs no guess about how hard the tasks are.

What this cannot tell: if the tasks are the ones your visitors really have, and if it is the same with an AI that you have not tried. The first one is up to you. For the second one there is `also`.

## The server for other AI programs

`unsnag mcp` is for AI programs that build a website, such as Claude Code, Codex and Cursor. They start it themselves and talk with it over stdin and stdout, in the Model Context Protocol. It has two tools, with the same code behind them as the command line:

- **`scan`** lists what is unclear, and says what to write in the source code instead. It only reads, and asks no AI.
- **`try_task`** sends up to 5 visitors through one task, without fixes. It tells every step, if it worked, why not, and what was unclear on the way.

The server starts no command, and [there is a reason for that](decisions.md#a-server-that-starts-nothing). On a public website, its visitors are as careful as with `--live`. How to connect it is in [The command line](cli.md#for-ai-programs-that-build-websites).

## What goes to an AI

It goes to the AI that you have chosen, and to nobody else. What `unsnag mcp` answers goes to the program that has asked, and so to the AI behind it.

| Who asks | What is sent |
|---|---|
| Visitors | the goal, the address, title and text of the page with the names and the values in its fields, and what was done so far |
| Fixer | the shortened HTML of the pages, the same pages as text, what presses did, the goals of the open tasks and up to 14 visits in short |
| Truth check | the HTML of single elements with the title of the page and the text next to them, their new names, and what presses did |
| Result check, only for `see` | the goal, the sentence, what was done, the answer, and the first 12,000 characters that people can read on the page |
| `unsnag init` | the text of up to 8 pages and the HTML of some things that can be on or off. Then the tasks are tried by visitors |
| A program that uses `unsnag mcp` | the paths of the pages, and short pieces of HTML of unclear things. For `try_task` also the steps, the answer, and the text of the last page if it did not work |

These never leave your computer:

- the files of your project
- the code in `enter`, cookies and storage
- what stands in password fields. An AI sees dots there, and in the kept pages they are empty.
- the kept pages as files, the report and the replays

`scan`, `serve`, `apply`, `build` and `setup` ask no AI at all. Unsnag has no statistics about its users, and those of Lightpanda are switched off. One thing is downloaded: the browser Lightpanda, once, from its releases on GitHub.

## Where it ends

- **Shadow DOM and frames.** `unsnag.js` does not look into these.
- **Agents that only look at pictures.** They never see hidden names.
- **Steps that nobody saw.** What no visitor and no press has reached mostly gets no fix.
- **Other websites.** A task can only go through one that is in [`hosts`](config.md#hosts-websites-that-belong-to-yours).
- **Canvas.** What is only painted has no elements that could get a name.
- **Lightpanda** can do less than Chrome. If a page does not work there, use `--browser chrome`.
- **Windows.** There is a program for it, but it was not tried on a real Windows computer yet. Lightpanda does not exist there, so it needs Chrome. If somebody kills Unsnag there, a copy of the website can stay behind.
