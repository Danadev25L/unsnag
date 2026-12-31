# The command line

```text
unsnag [command] [site] [options]
```

| Command | What it does | Asks an AI |
|---|---|---|
| `scan <site>` | lists what agents cannot make sense of | no |
| `init <site>` | writes the tasks into `unsnag.json` and proves each of them once | yes |
| none, or `run` | the whole loop: try, fix, try again | yes |
| `check` | tries the tasks with the fixes there are | yes |
| `serve [site]` | shows the website with the fixes in it | no |
| `apply <folder>` | writes the fixes into HTML files | no |
| `build` | makes `unsnag.js` from `unsnag.patch.json` | no |
| `demo` | makes the folder `unsnag-demo` for a small shop and runs the whole loop there | yes |
| `demo-shop` | only opens this shop, at `--port` or `4000` | no |
| `mcp` | a server for [AI programs that build websites](#for-ai-programs-that-build-websites) | only for `try_task` |
| `setup [names]` | connects this server with the programs on this computer | no |
| `help` | the same as `--help` | no |

The [GitHub Action](../README.md#the-website-fixes-itself) starts `unsnag action`, which is not made for people.

## The site

`<site>` can be written in many ways:

| You write | It is taken as |
|---|---|
| `http://localhost:3000/shop`, `localhost:3000` or `3000` | the address of a website that is running |
| `.` or another folder with a `package.json` | a project. Its script `dev`, `start`, `serve` or `preview` is used, in this order |
| `dist` or another folder with an `index.html` | finished files |
| `"npm run dev -- --port {port}"` | the command that starts it |

If there is an `unsnag.json`, you can leave the site out. If you give one anyway, it is used instead of the one in the file, with the tasks from the file. This is how you try your tasks on a preview or on an old version.

## Options

### Which tasks, and how much

| Option | Short | For | What it does |
|---|---|---|---|
| `--task <name>` | `-t` | run, check | only these tasks. The exact name counts first, or else every task with this in its name. Can be given several times |
| `--tries <n>` | | run, check | tries per task, `3` |
| `--rounds <n>` | | run, `check --fix` | how often the fixes may be improved, `3` |
| `--parallel <n>` | `-p` | init, run, check | visitors at the same time, `6` |
| `--max-cost <dollars>` | | run, `check --fix` | starts no new round when this is used up |
| `--fresh` | | run, `check --fix` | forgets the fixes from last time |
| `--count <n>` | | init | how many tasks to think of, `12` |
| `--pages <n>` | | init, scan | how many pages to look at, `8` for init and `12` for scan |

With `--task`, the new fixes are written into the folder `.unsnag`. The fixes for the whole website stay as they were, because the other tasks were not tried.

### Which AI and which browser

| Option | Short | What it does |
|---|---|---|
| `--model <name>` | `-m` | the AI that visits |
| `--fixer <name>` | | the AI that writes the fixes |
| `--judge <name>` | | the AI that checks names and results |
| `--also <names>` | | more AIs that visit before and after, with commas between them |
| `--browser <name>` | `-b` | `lightpanda` or `chrome` |
| `--live` | | allows a public website. Nothing is pressed only to see what it does, and visitors leave buttons alone that seem to pay, delete or send. `scan` and `serve` do not need it |

[Everything in unsnag.json](config.md#the-ais) lists the names of the AIs.

### For one command

| Option | Short | For | What it does |
|---|---|---|---|
| `--max <n>` | | scan | exit code 1 if more things than that are unclear |
| `--min <percent>` | | check | exit code 1 if fewer tasks than that work |
| `--fix` | | check | looks for new fixes if a task no longer works or a page has changed |
| `--bare` | | scan, check | without the fixes |
| `--port <n>` | | serve, demo-shop | where to show the website. Without it, `serve` takes `4400` or any other free one |
| `--write` | `-w` | apply | really writes. Without it, the changes are only shown |
| `--print` | | setup | changes nothing and shows how to do it by hand |
| `--remove` | | setup | takes it out again |
| `--npx` | | setup | the programs start Unsnag with `npx`, not from where it is now |

A page counts as changed if a fix finds nothing there any more, and more things have no name than when the fixes were made. A list that only happens to be empty is no change.

### For all of them

| Option | Short | What it does |
|---|---|---|
| `--config <file>` | `-c` | another file instead of `unsnag.json` |
| `--patch <file>` | | another file instead of `unsnag.patch.json` |
| `--json` | | prints the result as JSON |
| `--quiet` | `-q` | prints only the result |
| `--yes` | `-y` | does not ask before it goes on |
| `--help` | `-h` | prints the help |
| `--version` | `-v` | prints the version |

An option counts more than the same key in `unsnag.json`. What you give to `init`, such as `--model`, is written into the file.

## For AI programs that build websites

Claude Code, Codex, Cursor and other programs can use Unsnag while they work on your website. This command connects them. It shows what it has found and what it would do, and asks before it does it:

```bash
unsnag setup
```

To connect only some of them, give their names, for example `unsnag setup codex cursor`. The names are `claude`, `codex`, `gemini`, `opencode`, `cursor`, `vscode`, `windsurf`, `claude-desktop` and `t3`.

- **Claude Code, Codex, Gemini CLI and opencode** have a command of their own for this, and `setup` runs it. Codex stops a tool after a minute, so `setup` also gives it ten.
- **Cursor, VS Code, Windsurf and Claude Desktop** get an entry in their settings. A copy of the old file is kept next to it.
- **T3 Code** can only be connected by hand. `setup` says how.
- **Any other program** that can use MCP servers starts it with `unsnag mcp`<!--npm-->, or with `npx -y unsnag mcp`<!--/npm-->.

The programs start Unsnag from where it is now. If you move it, run `unsnag setup` again.

After that, the AI has two tools:

| Tool | What it takes | What it answers |
|---|---|---|
| `scan` | `site`, `pages` (12), `enter` | what is unclear, and what to write in the source code instead. It asks no AI and takes seconds |
| `try_task` | `site`, `task`, `text`, `tries` (1), `enter` | every step of a visitor, if it worked, why not, the last page as the visitor has read it, what was unclear, and the cost. It takes about half a minute |

- **`site`** is the address of a website that is running, or of a page on it, or the full path of a folder with an `index.html`. The server never starts a website itself.
- **`task`** is what a person would ask their AI to do there, with all names and numbers.
- **`text`** is something that can only be read at the end if it has worked. If it is there from the beginning, the tool refuses it. Without `text`, the AI in `--judge` decides.
- **`tries`** sends up to 5 visitors at the same time. They share the website, so this only fits if they cannot get in each other's way.
- **`enter`** is JavaScript that runs first, for example to sign in.

`try_task` really presses things, so use it on a copy on your own computer. On a public website, visitors leave buttons alone that seem to pay, delete or send. Without access to an AI, only `scan` is there.

`unsnag mcp` takes `--model`, `--judge` and `--browser`, and does not read `unsnag.json`.

## Exit codes

| Code | What it means |
|---|---|
| `0` | done |
| `1` | `check` or `scan` found something, see below |
| `2` | it could not be done. The reason stands in the error output |
| `130` | stopped with Ctrl+C. `serve` ends with `0` then, because that is how one ends it |

- **`scan`** ends with `1` only if you give `--max` and more things than that are unclear.
- **`check`** ends with `1` if a task no longer works that worked when the fixes were made. With `--min` it goes by the share of the tasks that work instead. With `--fix` it goes by the result after the repair.
- **The loop** ends with `0`, also if it could not make anything better. Use `--json` to look at the numbers.
- **`setup`** ends with `2` if it finds none of the programs, or if one could not be connected.
- **`mcp`** ends with `0` when the program that has started it hangs up.

A task counts as working if one of its tries works, up to the number in `tries`. An AI fails now and then for no reason, and this should not wake anybody up.

The first Ctrl+C stops the visitors, the browser and the copies of your website. The second one ends at once. Then a small helper stops what is left.

## Output

The result goes to the standard output, and everything else to the error output. So this gives a clean file: `unsnag scan . --json > scan.json`

| Command | What `--json` prints |
|---|---|
| `scan` | `{ site, pages, findings, controls, clear }`. A finding is `{ what, count, pages, find, name, html, path, mark }` |
| `init` | `{ config, tasks, dropped, spent, ms }` |
| run | `{ fixes, before, after, chance, hold, also, models, axe, spent, ms, files }`. `before` and `after` are `{ ok, tries, steps }` |
| `check` | `{ ok, rate, tasks, stale, model, spent, ms }`, and `fixed` if new fixes were looked for |
| `apply` | `{ written, files, odd, left, unused }` |

`serve` prints the address, `build` one line about the file, and `setup --print` the lines to copy.

In a finding, `what` is one of these words:

| `what` | What it means |
|---|---|
| `role` | it can be clicked, but nothing says so |
| `write` | it can be written in, but nothing says so |
| `name` | it has no name |
| `field` | it is a field, but it does not say for what |
| `mouse` | it only shows up under the mouse |
| `state` | it is switched on or chosen, but only its look says so |
| `sign` | it is only called by a sign, such as "×" |

## Files

A run of the loop writes these:

| File | What is in it |
|---|---|
| `unsnag.patch.json` | the fixes, and how the tasks went with them. Keep it in your repository |
| `unsnag.js` | the same for your website. It stands next to the patch |
| `.unsnag/report.html` | what happened, as a page |
| `.unsnag/replays.html` | tries step by step: of every task one without and one with the fixes |
| `.unsnag/FIXES.md` | the fixes as a list for your source code |
| `.unsnag/result.json` | everything as data |

If no fix made anything better, the patch and `unsnag.js` are not touched. The folder `.unsnag` keeps itself out of Git.

## Variables

| Variable | What it is for |
|---|---|
| `ANTHROPIC_API_KEY` | the key for Claude. Not needed if you are signed in with `claude` or `ant auth login` |
| `OPENAI_API_KEY`, `GEMINI_API_KEY`, `OPENROUTER_API_KEY` | the keys for these AIs |
| `PACENOTE_BASE_URL`, `PACENOTE_API_KEY` | address and key for `custom:<model>` |
| `PACENOTE_ENGINE` | `chrome`, if you always want this browser |
| `PACENOTE_BROWSER`, `CHROME_PATH` | where Lightpanda or Chrome is, if Unsnag does not find it |
| `NO_COLOR` | no colors in the terminal |
| `GITHUB_STEP_SUMMARY` | set by GitHub. The result is added to the page of the run |

Your website gets `PORT` in `serve`, and `SITE` in `reset`.
