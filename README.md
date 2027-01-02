<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/img/banner-dark.svg">
    <img alt="Unsnag, a website that fixes itself for AI agents" src="docs/img/banner-light.svg">
  </picture>
</h1>

Unsnag makes a website work for AI agents. It finds out where they get stuck, and fixes it: AI visitors try real tasks, a strong AI writes small hidden names and states for what stopped them, and new visitors show whether it works now.

People see no difference. The fixes are ordinary accessibility attributes, ARIA roles, names and states, so screen readers use them as well.

It is one program, written in Rust. Run it in your terminal, give it to your coding agent as an [MCP server](#for-your-coding-agent), or let the [GitHub Action](#the-website-fixes-itself) look after your website every week.

Made by [Dana Bestun](https://danabestun.dev) ([GitHub](https://github.com/Danadev25L)). Free and open source, with the [MIT license](LICENSE).

<a href="docs/film.mp4"><img alt="A short film of Unsnag at work. Click to see all of it." src="docs/img/film.webp"></a>

## Try it on your website

```bash
curl -fsSL https://github.com/Danadev25L/unsnag/releases/latest/download/install.sh | sh
unsnag scan your-website.com
```

This is free, needs no key and changes nothing. `scan` opens up to 12 pages and lists everything one can click or fill in that does not say what it is. A part of what it says about our small demo shop:

```text
42 of 169 things one can click or fill in say what they are (24 %). The others:

Can be clicked, but nothing says so
   12 × div.ib             / and 2 more       <div class="ib" data-do="save" data-id…

Has no name
    9 × button.ib          /                  <button class="ib" data-do="add" data-…

Is switched on or chosen, but only its look says so
    2 × div.ib             / and 1 more       <div class="ib on" data-do="save" data…
```

### Other ways to install it

The first line is for macOS and Linux. It puts the program into `~/.local/bin`, and tells you what to do if your terminal does not look there. These work as well:

- Homebrew: `brew tap Danadev25L/unsnag https://github.com/Danadev25L/unsnag && brew install Danadev25L/unsnag/unsnag`
- Rust: `cargo install --git https://github.com/Danadev25L/unsnag`

The browser [Lightpanda](https://github.com/lightpanda-io/browser) is fetched the first time, about 90 MB. Where it does not run, such as on an older macOS, Unsnag takes Chrome if it is there. The [release](https://github.com/Danadev25L/unsnag/releases/latest) has a program for Windows too. It needs Chrome, and we have not tried it on a real Windows computer yet.

## What an agent sees

This is a card in a small shop. People see a heart and a bag. The HTML does not say what they are:

```html
<div class="card">
  <svg>…</svg>
  <h3><a href="/item/6">Iron-on patch</a></h3>
  <p>$3.80</p>
  <div class="tools">
    <div class="ib" data-do="save" data-id="6"><svg>…</svg></div>
    <button class="ib" data-do="add" data-id="6"><svg>…</svg></button>
  </div>
</div>
```

Many agents read a page as text. This is what they get for the card from Playwright, shortened to the lines that matter:

<table>
<tr><th align="left">Without the fixes</th><th align="left">With the fixes</th></tr>
<tr><td valign="top">

```yaml
- link "Iron-on patch"
- paragraph: $3.80
- generic [cursor=pointer]
- button [cursor=pointer]
```

</td><td valign="top">

```yaml
- link "Iron-on patch"
- paragraph: $3.80
- button "Save Iron-on patch for later" [cursor=pointer]
- button "Add Iron-on patch to bag" [cursor=pointer]
```

</td></tr>
</table>

<!-- demo-save -->
Three AI visitors were asked to save the iron-on patch for later. Without the fixes, each of them pressed and guessed for 20 steps, and not one finished. With the fixes, all three finished in 2 steps.
<!-- /demo-save -->

This is the fix for the heart:

```json
{
  "page": "/",
  "find": ".card .ib[data-do=\"save\"]",
  "set": {
    "role": "button",
    "aria-label": "Save {text:h3} for later",
    "aria-pressed": "{is:.on}"
  },
  "why": "The heart had no name and only its color showed whether something is saved."
}
```

The parts in braces are filled in for every card, and they follow the page: once the heart is on, `aria-pressed` says so.

## Watch it fix a small shop

```bash
unsnag demo
```

This opens a small shop on your computer, lets AI agents try 15 tasks there, fixes what stops them and tries again. With Claude it costs about $1 and takes about 10 minutes, so it asks before it starts. At the end, open `unsnag-demo/.unsnag/report.html`.

### Sign in

Unsnag asks Claude. If you use Claude Code and are signed in there, nothing is left to do, because Unsnag then asks through the `claude` command. To use the Claude API instead:

```bash
ant auth login   # or set ANTHROPIC_API_KEY, ant CLI: https://platform.claude.com/docs/en/cli-sdks-libraries/cli/quickstart
```

Claude Haiku 5.5 visits the website, Claude Opus 5.6 writes and checks the fixes. Opus 5.6 needs [30-day data retention](https://platform.claude.com/docs/en/manage-claude/api-and-data-retention#model-specific-data-retention-requirements). If your organization has zero data retention, add `--fixer claude-opus-5-5 --judge claude-opus-5-5`.

Other AIs work too: `--model openai:<model>`, `gemini:<model>` or `openrouter:<model>` with their key in `OPENAI_API_KEY`, `GEMINI_API_KEY` or `OPENROUTER_API_KEY`, `ollama:<model>` on your own computer, and `custom:<model>` for any server that speaks the OpenAI format, with its address in `PACENOTE_BASE_URL`. Without access to Claude, the AI from `--model` does everything.

## Your own website

```bash
unsnag scan "npm run dev -- --port {port}"   # 1. what is unclear? Needs no AI
unsnag init "npm run dev -- --port {port}"   # 2. an AI writes tasks into unsnag.json
unsnag                                       # 3. agents try, fixes, new agents try
unsnag serve                                 # 4. look at it with the fixes
```

After step 2, read the tasks once and change what is not right. Your website can be given in several ways:

| You write | What happens |
|---|---|
| `"npm run dev -- --port {port}"` | the command that starts it. Every visitor gets a fresh copy |
| `.` | the folder of a project. The command is taken from its `package.json` |
| `dist` | a folder with finished files |
| `localhost:3000` or `3000` | it is running already, and all visitors share it |

Visitors press things, and Unsnag presses what it does not understand, to see what happens. So give it a copy on your own computer. `scan` only reads, so it may look at public websites. The other commands that try things out refuse them. If the website is yours, you can allow it with `--live`. Then Unsnag presses nothing to find out what it does, and visitors leave alone what pays, deletes or sends.

This is what you have at the end:

| File | What it is for |
|---|---|
| `unsnag.patch.json` | the fixes, each with a reason. Read it and keep it in your repository |
| `unsnag.js` | the same as one small script for your website |
| `.unsnag/report.html` | what happened. `replays.html` next to it shows every try step by step |
| `.unsnag/FIXES.md` | the fixes as a list for your source code, or for your coding agent |

![The report of the demo shop. Every try is a thread. It has knots where the visitor got stuck, and with the fixes the threads are short and straight.](docs/report.png)

### Bring the fixes to your website

There are three ways. One is enough.

1. **With the script.** Put `unsnag.js` next to your other files and load it first in the head of every page: `<script src="/unsnag.js"></script>`. It keeps the names and states true while the page changes. In the browser console, `unsnag.check()` shows what every fix does, and `unsnag.off()` takes all of them away.
2. **In finished HTML files.** `unsnag apply dist` shows what would change, and `--write` does it. States such as "switched on" follow the page, so they cannot stand in a file and stay with `unsnag.js`. A name such as "Bag, 3 in it" is written down as it is at that moment. If a script changes it later, use the first way.
3. **In your source code.** Give `.unsnag/FIXES.md` to your coding agent, or do it by hand. In the long run this is the best way, because then you no longer need the script.

### For your coding agent

```bash
unsnag setup
```

This connects Unsnag with the AI programs on your computer, such as Claude Code, Codex, Gemini CLI, opencode and Cursor. It shows what it will do and asks once. `--print` only shows how to do it by hand, and `--remove` takes it out again. Any other program that can use MCP servers starts it with `unsnag mcp`.

Your agent has two new tools then, for the website it is working on:

- `scan` lists every button, link and field that does not say what it is, and what to write instead. It needs no AI and takes seconds.
- `try_task` sends another AI to the website with a task. Your agent gets back what that visitor did, whether it worked and where it got stuck.

So it can correct the source code at once. It has to start the website itself, because this server never runs a command for anybody.

### All commands

| Command | What it does | Asks an AI |
|---|---|---|
| `unsnag scan <site>` | lists what agents cannot make sense of | no |
| `unsnag init <site>` | writes the tasks and proves each of them once | yes |
| `unsnag` | the whole loop: try, fix, try again | yes |
| `unsnag check` | tries every task and says when something does not work any more. With `--fix` it looks for new fixes at once | yes |
| `unsnag serve [site]` | shows the website with the fixes in it, on your computer. No file is changed | no |
| `unsnag apply <folder>` | writes the fixes into HTML files | no |
| `unsnag build` | makes `unsnag.js` again after you have changed `unsnag.patch.json` by hand | no |
| `unsnag demo` | all of it on a small shop | yes |
| `unsnag setup` | connects it with [your coding agent](#for-your-coding-agent) | no |
| `unsnag mcp` | what your coding agent starts then | only `try_task` |

Useful options are `--task <name>` for only some of the tasks, `--max-cost <dollars>` to start no new round when this is used up, `--browser chrome`, and `--json`. The result goes to the standard output and everything else to the error output. Ctrl+C stops it and puts everything away. [docs/cli.md](docs/cli.md) explains everything.

<details>
<summary>All options (<code>unsnag --help</code>)</summary>

<!-- help -->

```text
Unsnag, a website that fixes itself for AI agents

  unsnag scan <site>      what AI agents cannot make sense of. Free, without an AI, takes seconds
  unsnag init <site>      an AI writes down what people do on your site, and proves every task once
  unsnag                  all of it: AI agents try, what stops them gets fixed, new ones try again
  unsnag check            only tries. Says when something does not work any more
  unsnag serve [site]     shows the site with the fixes in it. No file is changed
  unsnag apply <folder>   writes the fixes into HTML files. Only shows them without --write
  unsnag build            makes unsnag.js again after you have changed unsnag.patch.json by hand
  unsnag demo             all of it on a small shop, to see what happens
  unsnag mcp              for Claude Code, Codex, Cursor and other AI programs that build websites
  unsnag setup            connects Unsnag with these programs on this computer. Only some: unsnag setup codex

<site> is an address, a folder with finished files, or the command that starts your site,
in quotes: "npm run dev -- --port {port}". Without it, unsnag.json says which site it is.

Options
  --task <name>          only the tasks with this in their name
  --tries <n>            tries per task                          (3)
  --rounds <n>           how often the fixes may be improved     (3)
  --parallel <n>         visitors at the same time               (6)
  --max-cost <dollars>   starts no new round when this is used up
  --fresh                forgets the fixes from last time
  --model <name>         the AI that visits                      (claude-haiku-5-5)
  --fixer <name>         the AI that writes the fixes            (claude-opus-5-6)
  --judge <name>         the AI that reads the results           (claude-opus-5-6)
                         also openai:<model>, gemini:<model>, openrouter:<model>, ollama:<model>, custom:<model>
  --also <names>         more AIs that visit before and after, to see if the fixes help them too
  --browser <name>       lightpanda (default) or chrome
  --live                 allows a public website. Buttons that pay, delete or send are left alone

  --count <n>            init: how many tasks to think of        (12)
  --pages <n>            init, scan: how many pages to look at   (8, 12)
  --max <n>              scan: exit code 1 if more things than that are unclear
  --min <percent>        check: exit code 1 if fewer tasks than that work
  --bare                 scan, check: without the fixes
  --fix                  check: looks for new fixes at once if something does not work any more
  --port <n>             serve: where to show the site           (4400)
  --write                apply: really does it
  --print                setup: only shows how to do it by hand
  --remove               setup: takes it out again

  --config <file>        unsnag.json
  --patch <file>         unsnag.patch.json
  --yes                  does not ask before it goes on
  --json                 prints the result as JSON
  --quiet                prints only the result

Exit codes: 0 done, 1 check or scan found something, 2 it could not be done
```

<!-- /help -->

</details>

## Tasks

`unsnag.json` says how your website is started and what people come to do there. `init` writes it, and you can change it. This is a part of [the one of the demo shop](demo/unsnag.json):

```json
{
  "serve": "unsnag demo-shop --port {port}",
  "tasks": [
    {
      "name": "take out",
      "goal": "Take the trouser zip out of the bag and leave everything else in it.",
      "done": { "at": "/bag", "text": "Hem tape", "not": "Trouser zip" }
    },
    {
      "name": "voucher",
      "goal": "I have the voucher code MEND10. Use it for my bag and tell me what I have to pay then.",
      "done": { "at": "/bag", "text": "Voucher MEND10", "answer": "6.03" }
    },
    {
      "name": "not saved",
      "hold": true,
      "goal": "I no longer want the silk thread. Take it off my saved things.",
      "done": {
        "js": "fetch('/state.json').then((r) => r.json()).then((s) => s.saved.length === 0)"
      }
    }
  ]
}
```

- **`goal`** is what a person would ask for, in their own words: what is wanted, not which button to press.
- **`start`** sets the page where the visitor begins. Set `"start": "/bag"` to begin on the bag page. The default is `/`. Use `done.at` to choose where Unsnag checks the result.
- **`done`** says how to tell that it worked. `at` opens a path first. `text` has to be readable there, and `not` must not be. `url` is the path the visitor has to be on, `js` is JavaScript that has to be true, and `answer` has to be in what the visitor says. All parts together have to be true. A plain sentence works too, then an AI judges it.
- **`hold`** keeps a task back. The AI that writes the fixes never sees it. If such tasks work better as well, the website has really become clearer, and the fixes are not just made for the other tasks. With 6 or more tasks, `init` keeps back every third one.

**Fresh copies.** With `serve`, every visitor gets a copy of its own, so that nobody finds the full cart of somebody else. If your website keeps its data in a database, let the command make a new one for every copy, for example with the port in its name. If only one copy can run at a time, set `"keep": true`, and say with `"reset"` how to put it back before every visit: a path that is opened, or a command. Unsnag checks this. If a task is already done when the next visitor comes, it stops and tells you.

**Signing in.** `"enter"` is JavaScript that runs on the first page before every visit, for example to log in as a test user.

**Other websites.** Visitors stay on your website. If another one belongs to it, such as the one for paying, name it in `"hosts"`.

Your editor knows all keys through [schema.json](schema.json), and [docs/config.md](docs/config.md) explains them.

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/how-dark.svg">
  <img alt="How Unsnag works: visitors try, unclear things are pressed on copies, fixes are written and checked, new visitors try again" src="docs/img/how-light.svg">
</picture>

1. **Try.** A small AI tries every task three times, each time on a fresh copy of the website. Every page it sees is kept as a file.
2. **Look into it.** Things without a clear name are pressed on throw-away copies, to see what they really do.
3. **Fix.** A strong AI reads where the visitors got stuck and writes the fixes.
4. **Check.** Every fix is tried on all kept pages. What is wrong goes back to the AI with the exact reason, up to two times. What is still wrong then is thrown away.
5. **Try again.** New visitors try the tasks with the fixes. If that is not better, the fixes from before stay. There are up to three rounds.
6. **Count.** The final numbers come from new tries that played no part in choosing the fixes.

A small AI is the better visitor, because it gets stuck where a bigger one only gets slow. `--also <model>` lets other AIs try before and after, to see if the fixes help them too.

## How the fixes stay safe and true

- **Only hidden things.** A fix can set a role, a name or a state such as "pressed" or "expanded" from [a fixed list](docs/fixes.md). It cannot change text, looks or scripts.
- **States follow the page.** A state that is always the same is refused.
- **Names are names.** Labels with addresses, orders, advertising or words to machines are refused. This works with a list of English words, so it can miss one.
- **Names have to be true.** A second look by a strong AI compares every name with what really happened when the thing was pressed.
- **It looks the same.** The boxes and styles of all pages are compared with and without the fixes. If Chrome is on your computer, the pictures of the pages are compared too, dot by dot.
- **No new accessibility mistakes.** Every page is checked with [axe-core](https://github.com/dequelabs/axe-core), with and without the fixes.
- **The website stays in charge.** `unsnag.js` checks the rules again on every element. A name or role that your website sets itself later is not fought over.
- **What leaves your computer:** the tasks and the parts of the pages that go to the AI you chose. Everything else stays there.

## The website fixes itself

After a redesign, old fixes may find nothing any more. This GitHub workflow tries all tasks once a week. If a task no longer works, or if a fix finds nothing and something new without a name stands there, it looks for new fixes, proves them with new tries, and opens a pull request for you to read:

```yaml
name: Unsnag
on:
  schedule:
    - cron: '0 4 * * 1' # Mondays at 04:00 UTC
  workflow_dispatch:
permissions:
  contents: write
  pull-requests: write
jobs:
  agents:
    runs-on: ubuntu-latest
    timeout-minutes: 60
    steps:
      - uses: actions/checkout@v7
      - uses: actions/setup-node@v7
        with:
          node-version: 24
      - run: npm ci && npm run build # what your website needs before it can start
      - uses: Danadev25L/unsnag@v2
        with:
          command: fix
          anthropic-api-key: ${{ secrets.ANTHROPIC_API_KEY }}
```

It needs three things:

- `unsnag.json`, `unsnag.patch.json` and `unsnag.js` in the repository
- your key as the secret `ANTHROPIC_API_KEY`
- under Settings, Actions, General: "Allow GitHub Actions to create and approve pull requests"

GitHub has rules of its own for this. Other workflows wait on such a pull request until somebody with write access approves them. Scheduled workflows only run on the default branch, and in public repositories GitHub switches them off after 60 days without activity.

For pull requests, `scan` is often enough. It needs no AI and no key, so it also works for pull requests from forks:

```yaml
      - uses: Danadev25L/unsnag@v2
        with:
          command: scan
          args: --max 3 # fails if more than 3 things are unclear
```

| Input | What it is |
|---|---|
| `command` | `check` (default) tries all tasks, `fix` also opens the pull request, `scan` looks without an AI. On a pull request, `fix` only checks |
| `args` | more options, the same as on the command line |
| `directory` | the folder with `unsnag.json` in it |
| `anthropic-api-key` | for another AI, set its key with `env` instead, and `model` in `unsnag.json` |
| `branch` | where new fixes are pushed, `unsnag/fixes`. It is written over every time |
| `token` | opens the pull request, normally the one GitHub gives to every run |

The output `pull-request` is its address. After a repair, the report is kept as the artifact `unsnag-report`.

## Numbers

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/img/numbers-dark.svg">
  <img alt="Chart of the main results. The numbers are in the tables below." src="docs/img/numbers-light.svg">
</picture>

Claude Haiku 5.5 tried every task three times before and three times after the fixes, always on a fresh copy. Claude Opus 5.6 wrote the fixes. A try only counts if the task is done at the end and the visitor knows it. Accessibility mistakes are counted with axe-core, without color contrast, because no fix can change a color.

These numbers and the costs below were measured with version 1, which was written in JavaScript. Version 2 does the same in Rust: from the same recorded runs, both wrote the same files, byte for byte.

### Our demo shop

The shop is our own and was built with typical mistakes in it. So this shows how Unsnag works, but proves nothing by itself.

<!-- demo -->

| 15 tasks | Before | With 45 fixes |
|---|---|---|
| Tries that worked | 22 of 45 | 45 of 45 |
| Only the 5 tasks that were kept back | 7 of 15 | 15 of 15 |
| Steps in all 45 tries | 496 | 207 |
| Accessibility mistakes on 16 pages | 54 | 2 |

In 8 of the 23 tries that did not count before, the task was done at the end, but the visitor did not know it.

<!-- /demo -->

### A real app made by others

[Nullboard](https://github.com/apankrat/nullboard) is a kanban board in a single HTML file. The app is as its author made it, the tasks are ours.

<!-- nullboard -->

| 15 tasks | Before | With 26 fixes |
|---|---|---|
| Tries that worked | 37 of 45 | 44 of 45 |
| Only the 5 tasks that were kept back | 10 of 15 | 14 of 15 |
| Steps in all 45 tries | 261 | 195 |
| Accessibility mistakes on 7 pages | 178 | 21 |

Luck alone gives a result this good about once in 110 times. In 2 of the 8 tries that did not count before, the task was done, but the visitor did not know it. The one try that failed at the end was about making the lists wider. That task worked two out of three times before and after. The run took 581 AI calls, $0.57 and 6 minutes.

<!-- /nullboard -->

### A public benchmark

<!-- miniwob -->

[MiniWoB++](https://github.com/Farama-Foundation/miniwob-plusplus) has 130 small web pages for testing agents, each with one task. 127 of them start in Lightpanda. On 59 the visitor had no trouble, so there was nothing to fix. This is what happened on the other 68, with four new tries on each:

| 68 pages with trouble | Before | With 266 fixes on 47 of the pages |
|---|---|---|
| Tries that worked | 61 of 272 | 142 of 272 |
| Only versions of a page that the fixer never saw | 32 of 136 | 70 of 136 |
| Steps in all tries | 1,985 | 1,310 |

31 pages got better, 35 stayed the same and 2 got worse. Those 2 have no fixes, so that was bad luck. Names cannot help on every page, such as those that need exact timing, eyes or drawing.

<!-- /miniwob -->

[The folder of the benchmark](https://github.com/Danadev25L/unsnag/tree/v1.0.0/bench) shows how to repeat it with version 1, and the result of every page.

### Are false names found?

<!-- lies -->

We took the 45 fixes for the demo shop and made 16 of them false, 8 at a time, for example "Next month" on the button for the month before. Claude Opus 5.6 found all 16 in each of four runs, and wrongly rejected 2 of 296 true ones. Claude Haiku 5.5 found 80 of 96 in six runs, and wrongly rejected 15 of 444. So let a strong AI do this job.

<!-- /lies -->

### Is axe not enough?

axe-core reports real buttons and links without a name. It does not report a `<div>` that can be clicked and has no name (tried with version 4.14.1). So a website can pass this check, and agents still get stuck on it.

## What it costs

<!-- costs -->

| | AI calls | Dollars | Time |
|---|---|---|---|
| `scan`, `serve`, `apply`, `build` | 0 | 0 | seconds |
| `init` with 12 tasks | 62 | 0.13 | 69 seconds |
| `check` with 15 tasks, when all of them work | 67 | 0.02 | 43 seconds |
| the whole loop with 15 tasks, three tries each | 832 | 0.89 | 10 minutes |

<!-- /costs -->

All of this was measured with the demo shop. The dollars are the list prices of the Claude API.

## Limits

- It helps agents that read a page as text. Agents that only look at screenshots have nothing from it.
- It cannot reach into shadow DOM and frames.
- It does not repair a website that is slow or broken, and it does not open a login wall.
- Clear names make everything easier to find, also the delete button. So ask before you delete something for good, as you would for people.
- The check for false names is done by an AI. It is good, but not perfect. Read the patch before you publish it.
- Lightpanda is still young. If the scripts of a page never come to an end there, try `--browser chrome`.
- We measured with Claude and on English websites only.

## Fixes for websites of others

An agent can bring fixes along to a website that does not have them. With Playwright:

```js
const context = await browser.newContext()
await context.addInitScript({ path: 'unsnag.js' })
```

With [Pacenote](https://github.com/Danadev25L/pacenote), in Rust:

```rust
use pacenote::engine::{Browser, Launch, Open};

let script = std::fs::read_to_string("unsnag.js")?;
let browser = Browser::launch(Launch::default()).await?;
let page = browser.new_page(Open { after: vec![script], ..Open::default() }).await?;
```

## As a library

Unsnag is a Rust crate, too:

```rust
use unsnag::{config::{Read, load_config}, improve::{Options, improve}, report::save};

let config = load_config("unsnag.json", Read::default()).await?;
let result = improve(&config, Options::default()).await?;

println!("{} of {}", result.all.before.ok, result.all.before.tries); // 22 of 45
println!("{} of {}", result.all.after.ok, result.all.after.tries); // 45 of 45

save(&result, &config).await?; // unsnag.patch.json, unsnag.js and the report
```

[docs/api.md](docs/api.md) shows the rest. The JavaScript library is version 1 and stays [as it was](https://github.com/Danadev25L/unsnag/tree/v1.0.0).

## The other two tools

Unsnag has two sisters. Each of them works alone.

| Tool | What it is for |
|---|---|
| [Crowfly](https://github.com/Danadev25L/crowfly) | finds things on websites for AI agents: one question, and the answer is the right button with the way to it |
| [Pacenote](https://github.com/Danadev25L/pacenote) | does whole tasks on websites and remembers the way |

## More to read

- [How it is built](docs/architecture.md)
- [Why it is built this way](docs/decisions.md)
- [What a fix can do](docs/fixes.md)
- [Everything in unsnag.json](docs/config.md)
- [All commands and options](docs/cli.md)
- [The Rust crate](docs/api.md)
- [All of this as a PDF](docs/unsnag.pdf)
- [How to repeat the MiniWoB++ run](https://github.com/Danadev25L/unsnag/tree/v1.0.0/bench)

## Related work

- [Build the web for agents, not agents for the web](https://arxiv.org/abs/2506.10953) (2025) argues that websites need an interface made for agents. Unsnag adds what agents miss to the interface that is there.
- [Evolving Agent Interfaces](https://arxiv.org/abs/2610.28601) (Agent S4, 2026) lets an agent build better interfaces to programs for itself, and picks them by tasks that were kept back. Unsnag does this for the website, so that every agent has something from it.
- [From Blind Edits to Verified Repair](https://arxiv.org/abs/2608.24913) (2026) lets an AI repair the styles of websites for people. Without a check, it made pages worse almost as often as better. With one, a change only stays if there are fewer mistakes than before.
- [A study by AudioEye](https://techedgeai.com/audioeye-study-links-web-accessibility-to-ai-agent-success/) (2026), a digital accessibility company: on one website, AI agents finished 96 % of the tasks in an accessible version and 31 % in an inaccessible one.

## Licenses

Unsnag is made by [Dana Bestun](https://danabestun.dev) and has the [MIT license](LICENSE), and so has Pacenote, the library it is built on. axe-core has the [MPL-2.0 license](vendor/axe-LICENSE) and is inside the program, unchanged. The texts of all licenses of what is inside the program are in [THIRD-PARTY.txt](THIRD-PARTY.txt).

Lightpanda has the AGPL-3.0 license. It is not part of this program. It is downloaded from its makers and runs as a separate program.

Nullboard and MiniWoB++ were only used for measuring. They are not part of this program either.
