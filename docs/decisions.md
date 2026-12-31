# Why it is built this way

These are the main decisions, each with its reason, its price and the numbers that spoke for it. The numbers were measured on <!--= {date} -->2026-12-31<!--/--> with <!--= {visitor} -->Claude Haiku 5.5<!--/--> as the visitor and <!--= {fixer} -->Claude Opus 5.6<!--/--> as the fixer and judge. Most of them come from version 1. Version 2 does the same, and [the last section](#one-program-in-rust-not-a-javascript-package) says how we know. The demo shop is our own, so it shows how something works, but proves nothing about other websites.

## Hidden names, not a changed website

What stops an agent is mostly small: a heart that is only a drawing, or a button whose color alone says that it is on. A role, a name and a state are enough to repair that, and HTML has places for them that screen readers have used for years. Nobody has to touch the source code.

Changing the source would have to work with every framework, and a mistake could break the website. A wrong hidden name is bad too, but the website goes on working.

**The price:** a script has to be loaded, and agents that only look at screenshots have nothing from it. In the long run the names belong into the source. That is why every run also writes `FIXES.md`, a list for people or for a coding agent.

## Templates, not fixed words

"Save Silk thread for later" is right for one card. `Save {text:h3} for later` is right for all of them, also for the goods of next week. The same is true for states: `{is:.on}` follows the page, a fixed `true` is wrong as soon as somebody presses the button.

The <!--= {shop.fixes} -->45<!--/--> fixes for the demo shop give names, roles and states to <!--= {shop.elements} -->390<!--/--> elements on the <!--= {shop.pages} -->16<!--/--> pages that were checked at the end.

**The price:** a template can meet a card that is built differently. So a part is only filled in if there is exactly one place it can come from. If not, the element stays as it was. A wrong name is worse than none.

## A list of what is allowed, not free code

It would be easy to let the AI write a small script. But the AI reads pages that may have been written by strangers, and what it writes ends up on a website. With a free script, one clever sentence on a page could do anything there.

So a fix is no code. It is a selector, and a few attributes from a fixed list. The worst it can do is to give a wrong name, and that is what the other checks look for.

**The price:** some things cannot be repaired, such as an order that is confusing, or a missing explanation. A list of English words keeps out names that advertise, give orders or speak to machines. It can miss one, and it also refuses a harmless name now and then.

## The rules are checked twice

The patch is checked when it is written and whenever it is read. The script checks every element once more inside the page. That looks like double work, but the two know different things. The first one knows the fix. Only the second one knows what the selector hits today. A redesign can turn a `<div>` into a real button, and then the fix has to stand back.

## Kept pages, not the running website

Every fix is tried on every page, up to three times in a round. On a running website, this would take much longer, and the page would be a little different every time.

On files it is fast and always the same. For <!--= {safety.pages} -->30<!--/--> pages, comparing the look takes <!--= {safety.look} -->0.6<!--/--> seconds, axe-core <!--= {safety.axe} -->0.9<!--/--> seconds, and comparing the pictures in Chrome <!--= {safety.pictures} -->6.5<!--/--> seconds.

**The price:** a file has no scripts. What only happens after a click has to be reached and kept first. The prober does most of that.

## Pressing it, not guessing

An AI could read the HTML and guess what a button does. But a class such as `ib gone` does not say it, and a wrong guess becomes a wrong name. So unclear things are pressed in a copy that is thrown away, two times, and what changes is written down.

In the demo shop, <!--= {shop.pressed.all} -->54<!--/--> things were pressed. <!--= {shop.pressed.switches} -->13<!--/--> were switches, <!--= {shop.pressed.open} -->4<!--/--> led to another page, and after <!--= {shop.pressed.nothing} -->8<!--/--> of them nothing was different. Switches matter most, because their state is what visitors miss: in <!--= {shop.unsure} -->8<!--/--> of <!--= {shop.failed} -->23<!--/--> tries that failed, the task was done, and the visitor did not know it.

**The price:** Unsnag needs a copy where nothing can break. For a public website there is `--live`. Then nothing is pressed only to see what it does, so less is known.

## A separate question about the truth

Whoever has written a name finds it good. So another question goes to a strong AI, without the tasks and without the visits: here is an element, here is its name, and this is what happened when it was pressed. Is that true?

We tested it with <!--= {lies.planted} -->16<!--/--> false names among the <!--= {lies.good} -->45<!--/--> fixes, such as plus and minus swapped, or a button that hides that it deletes something.

| Who checks | False names found | True names rejected |
|---|---|---|
| <!--= {fixer} -->Claude Opus 5.6<!--/-->, <!--= {lies.strong.runs} -->4<!--/--> runs | <!--= {lies.strong.found} of {lies.strong.of} -->64 of 64<!--/--> | <!--= {lies.strong.false} of {lies.strong.checked} -->2 of 296<!--/--> |
| <!--= {visitor} -->Claude Haiku 5.5<!--/-->, <!--= {lies.small.runs} -->6<!--/--> runs | <!--= {lies.small.found} of {lies.small.of} -->80 of 96<!--/--> | <!--= {lies.small.false} of {lies.small.checked} -->15 of 444<!--/--> |

This is why the strong AI is the judge, although it costs more.

## Exact complaints, then the bin

An AI repairs its work well if it is told exactly what is wrong. "Fix 7 finds nothing on 4 pages" is worth more than "please check again". All complaints come from code or from the truth check, so they are facts.

In the demo run, the first answer had <!--= {shop.draft.fixes} -->44<!--/--> fixes and <!--= {shop.draft.wrong} -->2<!--/--> complaints. After one repair there were <!--= {shop.draft.repaired} -->45<!--/--> fixes and no complaint.

After two repairs it ends. What is still wrong is thrown away, because a missing name can be found next time, and a wrong one does harm until then.

## Only what is better stays

Fixes that are allowed, true and invisible can still be of no use, or even make a page harder to read. So a round only counts if more tries work than before, or as many with fewer steps.

The visits by which fixes were chosen are not used for the final numbers. If you throw three dice and keep the best one, its number says little about the dice. The final numbers come from new visits.

**The price:** one more tour of all tasks, <!--= {shop.tries} -->45<!--/--> visits in the demo shop.

## Some tasks are kept back

An AI that knows the tasks could write names that help with exactly these tasks. So with 6 or more tasks, every third one is kept back, and the fixer never hears of it.

These tasks went from <!--= {shop.hold.before} -->7<!--/--> to <!--= {shop.hold.after} -->15<!--/--> of <!--= {shop.hold.tries} -->15<!--/--> tries in the demo shop, and from <!--= {nullboard.hold.before} -->10<!--/--> to <!--= {nullboard.hold.after} -->14<!--/--> of <!--= {nullboard.hold.tries} -->15<!--/--> in Nullboard, a real app that others have made.

**The price:** the fixer does not see problems that only these tasks meet.

## A small AI visits

This one is reasoning, we have not measured it. A big AI may find its way in the end by trying everything. Then the task counts as done, and nobody sees that the website is hard to use. A small one gives up or goes in circles, and that shows the place. It is also cheap: the <!--= {shop.calls} -->832<!--/--> questions of the demo run cost $<!--= {shop.dollars} -->0.89<!--/--> together with the strong AI.

If the fixes help other AIs as well can be tried with `also`.

## Visitors get no help

Pacenote can read a page much better than most agents. It takes hints from class names and pictures. If the visitors read pages like that, everything would work, and nothing would be learned.

So they get what most browser agents get today: the page in the form of Playwright's snapshot, where a `<div>` without a role is only called `generic`. A test in Pacenote reads the same pages with Playwright itself, and every line has to be the same. Three things are different on purpose: a password is only shown as dots, frames from other websites stay closed, and text that looks like an order to an AI gets a mark.

The better eyes are used in `unsnag init`. There a task has to be possible at all, and the website does not have to be clear yet. In the demo shop, <!--= {init.proven} -->12<!--/--> of <!--= {init.tasks} -->12<!--/--> tasks could be proven this way.

## A copy for every visitor

If two visitors share a website, the second one finds the cart of the first one. Then a task is done before it begins, or cannot be done any more, and all numbers are wrong without anybody noticing.

So `serve` starts a new copy for every visitor. And because not every website forgets what happened, Unsnag checks it: after the first success, the same check has to fail on a new copy.

**The price:** a run with the demo shop starts more than 200 copies. A website that takes ten seconds to start needs patience, or `keep` and `reset`.

## Visitors stay on your website

On a copy, everything may be pressed. If a page of it leads to another website, that must not go on there. So visitors and the prober only go to your website, and to the ones that you list in [`hosts`](config.md#hosts-websites-that-belong-to-yours).

**The price:** a task that goes through another website, such as paying in test mode, does not work until somebody has written that website down.

## A server that starts nothing

An AI that builds a website can correct the source code at once. So `unsnag mcp` makes no fixes. It answers two questions: what is unclear, and does a task work?

It could also start the website by itself, and that would be handy. But the other AI may have read a page with orders in it, and a command from there would then run on your computer. So the server only takes the address of a website that is running, or a folder with finished files.

**The price:** somebody has to start the website first. If the server is given a project, it says which command looks right.

## Lightpanda, and Chrome for the pictures

Lightpanda is a small browser made for machines. It paints nothing, so it is fast. `unsnag scan` on the demo shop takes <!--= {scan.wholeCommand} -->0.5<!--/--> seconds with it and <!--= {scan.wholeCommandChrome} -->1.1<!--/--> seconds with Chrome, from the start of the command to its end.

It cannot tell what a page looks like as a picture. If Chrome is on the computer, the pictures of all pages are compared there. If not, only styles and boxes are compared, in Lightpanda, and the report speaks only of these.

**The price:** Lightpanda is young. A few websites do not work in it, and for these there is `--browser chrome`.

## axe-core checks, but it does not lead

axe-core is the usual tool to find accessibility mistakes, so one could begin with its list. But it does not report a `<div>` that can be clicked and has no name (tried with version 4.14.1). It only reports real buttons and links. These `<div>`s are where agents get stuck.

So the visits say what has to be fixed. axe-core has another job: with the fixes, there must not be a single new mistake. On both websites there were fewer: <!--= {shop.axeBefore} -->54<!--/--> before and <!--= {shop.axeAfter} -->2<!--/--> after on <!--= {shop.pages} -->16<!--/--> pages of the demo shop, and <!--= {nullboard.axeBefore} -->178<!--/--> before and <!--= {nullboard.axeAfter} -->21<!--/--> after on <!--= {nullboard.pages} -->7<!--/--> pages of Nullboard.

## One program in Rust, not a JavaScript package

Version 1 was written in JavaScript, without a build step. The part that runs inside a website has to be JavaScript anyway, and a changed line could be tried at once.

But whoever wanted to look at a website a single time needed Node.js first. And every AI program that is connected with `unsnag mcp` keeps it running the whole day, so it should be small. Version 2 is one file, and all it needs is a browser.

| | Version 1, JavaScript | Version 2, Rust |
|---|---|---|
| What has to be there first | Node.js 22 or newer | nothing |
| Size without the browser | <!--= {rust.disk.one} -->28.6<!--/--> MB in <!--= {rust.disk.packages} -->11<!--/--> packages, and Node.js | <!--= {rust.disk.two} -->24.8<!--/--> MB in one file |
| A start, `unsnag --version` | <!--= {rust.start.one} -->80<!--/--> ms | <!--= {rust.start.two} -->6<!--/--> ms |
| `unsnag scan` of the demo shop | <!--= {rust.scan.one} -->0.46<!--/--> seconds | <!--= {rust.scan.two} -->0.35<!--/--> seconds |
| Memory of `unsnag mcp` while it waits | <!--= {rust.memory.one} -->60.4<!--/--> MB | <!--= {rust.memory.two} -->8.6<!--/--> MB |

Both were measured in turns on the same Mac with an Apple chip. Other programs were busy there, so the times are the fastest of <!--= {rust.start.runs} -->100<!--/--> starts and of <!--= {rust.scan.runs} -->32<!--/--> scans. A scan saves little more than the start, because the browser does the rest, and that is the same in both.

**How we know that both do the same.** Version 1 worked through real pages, real visits and thousands of spoiled copies of them, and wrote down every answer. Version 2 got the same, and the answers were compared letter by letter. For patches, settings, HTML files and headers alone, these are <!--= {rust.same.lines} -->151,582<!--/--> lines, and all of them are equal. From <!--= {rust.same.results} -->166<!--/--> recorded results, both make the same report, the same list of fixes, the same patch and the same `unsnag.js`. The tests of version 1 that start the program from outside pass with version 2 as well.

**The price:** a change has to be compiled before it can be tried, and every release is built for five systems. A JavaScript program can no longer import Unsnag. It can start it as a command, or stay on [version 1](https://github.com/Danadev25L/unsnag/tree/v1.0.0).
