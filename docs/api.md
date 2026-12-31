# From JavaScript

What the command line does with a website can also be done from your own code. The package has types for TypeScript. All functions are for Node.js 22 or newer.

```js
import { improve, loadConfig, save } from 'unsnag'

const config = await loadConfig('unsnag.json')
const result = await improve(config)
console.log(`${result.all.before.ok} → ${result.all.after.ok} of ${result.all.after.tries}`)
await save(result, config)
```

## Overview

| Function | What it does | Asks an AI |
|---|---|---|
| [`loadConfig`, `complete`](#the-config) | read a config and fill in what is not set | no |
| [`improve`](#improve) | the whole loop | yes |
| [`check`](#check) | tries the tasks with a patch | yes |
| [`draft`](#draft) | writes tasks and proves them | yes |
| [`scan`](#scan) | lists what is unclear | no |
| [`build`, `checked`, `problem`](#the-patch) | work with a patch | no |
| [`serve`](#serve) | a website with the fixes in it | no |
| [`apply`](#apply) | writes fixes into HTML files | no |
| [`save`, `html`, `markdown`, `briefly`, `state`](#the-result-as-files) | the result as files and texts | no |

All that can go wrong is thrown as an error with a message for people.

## The config

**`await loadConfig(path = 'unsnag.json', { over, from, live })`** reads the file, checks it and puts in what is not set. `over` holds values that count more than the file. `from` is another place where the same website is: `{ site }`, `{ serve }` or `{ folder }`. `live: true` allows a public address.

**`complete(config, { dir, live, file })`** does the same with an object instead of a file. Paths are seen from `dir`. `file` is the name that stands in front of an error, `unsnag.json` if nothing is given.

```js
const config = complete({
  folder: 'dist',
  tasks: [{ goal: 'Find out when the shop opens.', done: { answer: '10' } }],
})
```

**`await source(text, cwd)`** turns what people type for a website into `{ site }`, `{ folder }` or `{ serve }`. **`await guess(folder)`** looks how a project is started. **`await tryOut(config)`** starts the website twice at the same time and gives `{ two, ms, why }`. If `two` is false, only one copy can run. **`minds(config)`** says which AI visits, writes and judges.

## improve

**`await improve(config, options)`** is the whole loop. It gives a [result](#the-result). It writes no files, `save` does that.

| Option | What it is |
|---|---|
| `on` | a function `(what, data)` that hears what is going on, see [events](#events) |
| `signal` | an `AbortSignal`. When it is aborted, everything is put away and the call throws |
| `fixes` | the fixes from last time, to go on with |
| `browser` | a browser from Pacenote that is open already |
| `pictures` | a Chrome from Pacenote for comparing pictures. `null` switches this off. Without it, Chrome is used if it is there |
| `make` | makes the AI for a name. For tests, or for an AI of your own |

### The result

| Part | What it is |
|---|---|
| `tasks`, `fixes` | the tasks, and the fixes that were kept |
| `before`, `after` | every single visit |
| `all` | `{ before, after, chance, tasks }`. `before` and `after` hold `tries`, `ok`, `steps`, `cost` and more. `chance` is how likely luck alone gives a result this good |
| `hold` | the same, only for the tasks that were kept back. `null` if there are none |
| `rounds` | `{ ok, tries, steps, fixes, kept }` for every round |
| `named` | for every fix: how many elements it reaches, examples, and how many visits used it |
| `left` | how many kinds of things still have no name, for every kind of page |
| `dropped` | `{ fix, why }` for what was thrown away |
| `places` | where visitors got stuck before |
| `proofs` | what the unclear things do when they are pressed |
| `safe` | `{ pages, pictures, axe: { before, after } }` |
| `also` | the same comparison for the other AIs |
| `models`, `site`, `date` | which AIs, which website, when |
| `spent`, `ms` | `{ calls, in, out, cost }` and the time |

## check

**`await check(config, patch, options)`** tries every task with the fixes in the patch. A task that fails is tried again, up to `tries` times. The options are `on`, `signal`, `make` and `browser`, and `bare: true` tries without the fixes.

```js
const { tasks, stale, rate } = await check(config, patch)
const lost = tasks.filter((t) => t.lost)
```

- `tasks` holds `{ task, hold, tries, ok, steps, why, was, lost }`. `was` is how it went when the fixes were made, such as `"3/3"`. `lost` means that it worked then and does not any more.
- `stale` holds `{ fix, page }` for fixes that find nothing any more on a page they are made for, while more things have no name there than before.
- `rate` is the share of the tasks that work, from 0 to 1.

## draft

**`await draft(config, { count, pages, on, signal, browser, make })`** looks at the website and lets an AI write tasks. It gives `{ tasks, dropped, pages, spent }`, and only tasks that were really done once are in `tasks`. **`written(settings, tasks)`** makes the text of an `unsnag.json` from them.

## scan

**`await scan(config, { pages, fixes, browser, signal, on })`** needs only a place, for example `{ site }`. With `fixes`, it looks at the website as it is with them.

```js
const { clear, controls, findings } = await scan({ folder: 'dist' })
console.log(`${clear} of ${controls} are clear`)
for (const f of findings) console.log(f.count, UNCLEAR[f.what], f.find)
```

**`await look(browser, address, options)`** does it with a browser of yours. **`await crawl(browser, address, job, options)`** walks through a website link by link and calls `job(page, { path, kind, title })` on every page.

## The patch

**`build(patch)`** makes the text of `unsnag.js`.

**`checked(patch)`** gives the patch back, or throws if anything in it is not allowed. **`problem(fix)`** does it for one fix and gives the reason, or an empty text if it is fine:

```js
problem({ find: '.buy', set: { 'aria-label': 'Best offer' } })
// 'a label must not advertise ("Best offer")'
```

What may be set is in `ROLES`, `STATES` and `ATTRIBUTES`, see [What a fix can do](fixes.md).

**To bring the fixes along** to a website that does not have them:

```js
const page = await browser.newPage({ after: [build(patch)] }) // Pacenote
await context.addInitScript({ content: build(patch) }) // Playwright
```

## serve

**`await serve(address, { script, port, host, on })`** puts a small server in front of a website and adds the script to every page. It gives `{ url, close }`. `script` is a text, or a function that gives one. **`fresh(file, say)`** makes such a function: it reads the patch again whenever the file has changed.

```js
const { url, close } = await serve('http://localhost:3000', { script: build(patch) })
```

Without `port`, a free one is taken. Without `host`, only this computer can use it.

## apply

**`await apply(folder, fixes, { browser, write })`** writes fixes into HTML files. Without `write: true`, nothing is changed on the disk.

```js
const { files, left } = await apply('dist', patch.fixes, { browser })
for (const { file, changes } of files)
  for (const c of changes) console.log(file, c.line, c.attr, c.now)
```

`files` holds `{ file, changes, text }`, where `text` is the new content. `left` are the fixes that need `unsnag.js`, `unused` the ones that fit nothing in these files, and `odd` the files that are not UTF-8.

## The result as files

**`await save(result, config)`** writes the patch, `unsnag.js` and the folder with the report, and gives the paths: `{ patch, script, report, replays, list, result }`.

For your own use there are the single parts: **`patchOf(result)`** is the patch as an object, **`html(result)`** the report as a page, **`markdown(result)`** the list for the source code, **`briefly(result)`** only the numbers, and **`state(result)`** a short text for the page of a run on GitHub. `state` also takes what `check` gives.

**`compare(before, after)`** puts two lists of visits side by side. **`chance(tasks)`** works out how likely luck is, and **`odds(p)`** says it in words.

## Events

`on(what, data)` hears what is going on. The command line prints its lines with it.

| `what` | `data` | When |
|---|---|---|
| `note` | a text | something that people should know |
| `tour` | `{ phase, tries, model }` | visitors are sent |
| `visit` | `{ phase, task, ok, why, steps }` | one of them is done |
| `toured` | `{ phase, ok, tries, steps }` | all of them are done |
| `probing`, `probed` | `{ pages }`, `{ controls }` | unclear things are pressed |
| `writing` | `{ pages }` | the AI writes fixes for these kinds of pages |
| `checked` | `{ fixes, notes, open }` | fixes were tried. `notes` says what is wrong |
| `repairing` | `{ notes }` | the AI corrects them |
| `round` | `{ round, kept, fixes }` | a round is over |
| `safe` | `{ pages, pictures, axe }` | the last check of all pages |
| `looked`, `drafted`, `tried` | `{ pages }`, `{ tasks, again }`, `{ task, ok, why }` | only `draft`: pages read, tasks written, one task tried |

## Smaller parts

For your own experiments:

- **`new App(config)`** makes copies of a website. `app.use(async (address) => …)` gives a fresh one, and `app.close()` stops all of them.
- **`await visit({ browser, app, task, ai, judge, fixes, steps, on })`** sends one visitor through one task. `on(event)` hears every step: `event.type` is `act` then, and `event.text` says what was done.
- **`await Crew.open(config, options)`** holds a browser, the copies and the AIs together. `crew.tour({ phase, tasks, fixes })` sends all visitors. `crew.close()` puts everything away.
- **`view(snapshot, { max, part })`** is a page as text, the way the visitors see it. `VISITOR` is what they are told.
