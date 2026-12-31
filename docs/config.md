# Everything in unsnag.json

`unsnag.json` says which website Unsnag looks after and what people come to do there. `unsnag init` writes it. After that it is yours: read the tasks, change what is not right, and keep the file in your repository.

This is enough to begin with:

```json
{
  "$schema": "https://raw.githubusercontent.com/Danadev25L/unsnag/v2/schema.json",
  "serve": "npm run dev -- --port {port}",
  "tasks": [
    {
      "name": "two mugs",
      "goal": "Put two blue mugs into my cart.",
      "done": { "at": "/cart", "text": "Blue mug × 2" }
    }
  ]
}
```

With the line `$schema`, your editor explains every key and marks mistakes while you type.

## All keys

One of `serve`, `folder` and `site` is needed. Everything else has a value that fits most websites. If there is a key that Unsnag does not know, it says which one and in which file, and stops.

| Key | Value | Without it | What it is |
|---|---|---|---|
| `serve` | text | | the command that starts a copy of the website |
| `folder` | text | | a folder with finished files |
| `site` | text | | the address of a website that is running already |
| `keep` | true or false | `false` | with `serve`: only one copy, used by all visitors one after the other |
| `reset` | text | | a path or a command that puts a shared website back before every visit |
| `enter` | text | | JavaScript that runs before every visit, for example to log in |
| `cwd` | text | `.` | the folder in which `serve` and `reset` run |
| `hosts` | list of texts | | other websites that belong to this one. Visitors go nowhere else |
| `tasks` | list | | what people come to do |
| `tries` | number from 1 | `3` | how often every task is tried |
| `rounds` | number from 0 | `3` | how often the fixes may be improved |
| `steps` | number from 1 | `20` | after so many looks at the page a visitor has to give up |
| `parallel` | number from 1 | `6` | visitors at the same time. `1` with `reset`, and with `keep` |
| `maxCost` | number from 0 | | no new round once so many dollars are used up |
| `model` | text | `claude-haiku-5-5` | the AI that visits |
| `also` | list of texts | | more AIs that visit before and after |
| `fixer` | text | `claude-opus-5-6` | the AI that writes the fixes |
| `judge` | text | `claude-opus-5-6` | the AI that checks names and results |
| `browser` | `lightpanda` or `chrome` | `lightpanda` | what the visitors use |
| `patch` | text | `unsnag.patch.json` | the file for the fixes. `unsnag.js` is written next to it |
| `out` | text | `.unsnag` | the folder for reports |

Paths are seen from the folder in which `unsnag.json` is.

## Which website

### `serve`: a fresh copy for every visitor

```json
{ "serve": "npm run dev -- --port {port}" }
```

This is the best way. `{port}` is replaced by a free port, wherever it stands in the command. The variable `PORT` is set as well, for programs that read it.

Every visitor gets a copy of its own. Without that, the second visitor would find the cart that the first one has filled, and a task would count as done before anybody has begun. Unsnag starts up to two copies ahead, so that nobody has to wait, and stops each copy when its visitor is done.

- A copy has to answer on `http://127.0.0.1:{port}` within 60 seconds.
- A run starts many copies. For the 15 tasks of the demo shop it was more than 200. So a finished build, which starts faster than a development server, saves a lot of time.
- The copy gets all variables of the terminal in which Unsnag was started.

**With a database,** let every copy have its own. The port is a good name for it:

```json
{
  "serve": "cp test/seed.db /tmp/{port}.db && DATABASE=/tmp/{port}.db npm start"
}
```

### `folder`: finished files

```json
{ "folder": "dist" }
```

Unsnag shows the files itself, the way most hosts do: `/about` is `about.html` or `about/index.html`. If there is no file for a path, it shows `404.html`, or else `index.html`, as an app with its own paths needs it. All visitors use the same files. What they change stays in their own browser.

### `site`: it is running already

```json
{
  "site": "http://localhost:3000",
  "reset": "npm run db:reset"
}
```

All visitors share this website. If it remembers what they do, it has to be put back before every visit. That is what `reset` is for.

A public address is refused, because Unsnag presses everything it does not understand. If it is your website and nothing can break, add `--live` to the command. Then nothing is pressed only to see what it does, and visitors leave buttons alone that seem to pay, delete or send. So less is found out than on a copy. `--live` is not possible in the file, so that nobody does it by mistake.

### `reset`

- **A path** such as `/test/reset`, or a whole address. It is opened before every visit and has to answer with success.
- **A command** such as `npm run db:reset`. It finds the address of the website in the variable `SITE`, and has to end without an error.

With `reset`, the visitors come one after the other, so that nobody is put back in the middle of a task. If your website keeps people apart, for example by a cookie, you can set `parallel` higher.

### `keep`

Some websites can only run once at a time, for example because the port is fixed. Then `"keep": true` starts one copy for everybody. `unsnag init` tries this out and sets it by itself. Use `reset` as well if this copy remembers anything.

### `hosts`: websites that belong to yours

```json
{
  "serve": "npm run dev -- --port {port}",
  "hosts": ["login.example.com", "checkout.example.com"]
}
```

Unsnag tries things out, and that must not happen on the website of somebody else. So visitors stay on yours. A link to another website is not opened. If a script leads there, that page is loaded, but the visitor sees nothing of it and goes back.

Some tasks have to go through another website, for example to sign in or to pay in test mode. List it in `hosts`. Names below it, such as `eu.checkout.example.com`, are allowed too. Only list websites where nothing can break, because visitors press things there as well.

If your website runs on this computer, all other ports of this computer belong to it anyway. `hosts` is only about where visitors go. What your pages load from other servers, such as pictures or statistics, is not stopped.

### How Unsnag notices that something stays

Some checks need no AI and no answer: `text`, `not` and `js`. Unsnag tries them two times without a visitor.

1. Before the first visit, on an untouched copy. If the check is passed there, it proves nothing, and the run stops.
2. On a new copy, after the first visitor has done the task. If the check is passed there, the website has kept what the visitor did, and the run stops as well.

In both cases it says which task it was and what you can do. This costs nothing, because no AI is asked.

## Signing in

`enter` is JavaScript. It runs on the first page, before every visit, and may use `await`:

```json
{
  "enter": "await fetch('/login', { method: 'POST', body: new URLSearchParams({ name: 'test', password: 'test' }) })"
}
```

After that, the visitor opens the page where the task begins, with the cookies and the storage from `enter`. You can also fill in and send a form, or put something into `localStorage`. If the code fails, the run stops and says why.

Use a test user on a copy. The code itself is not sent to an AI, but it stands in a file that others may read.

## Tasks

A task is something a person would ask an AI agent to do on your website.

| Key | What it is |
|---|---|
| `goal` | what the person wants, in their own words. Needed |
| `done` | how to tell that it worked. Needed |
| `name` | a short name for reports and for `--task`. Without it, the beginning of the goal is used. Every name can only be there once |
| `start` | the path where it begins, normally the front page |
| `hold` | `true` keeps the task back: the AI that writes the fixes never sees it |

### A good goal

Say what is wanted, with all the facts it takes, and not which button to press. "Put two blue mugs into my cart" is a goal. "Click the plus next to the mug" is a manual, and it would hide the problem you are looking for.

### A good check

`done` is a list of facts. All that are there have to be true at the end.

| Key | It is true if | Example |
|---|---|---|
| `at` | this path is opened first. All parts below look at that page | `"/cart"` |
| `text` | people can read this on the page. A text, or a list of texts | `"Blue mug × 2"` |
| `not` | people cannot read this on the page. A text, or a list | `"Your cart is empty"` |
| `js` | this JavaScript gives something true. It may be a promise | `"fetch('/api/cart').then((r) => r.json()).then((c) => c.items.length === 2)"` |
| `url` | the visitor has ended on this path. `*` stands for anything | `"/orders/*"` |
| `answer` | the answer of the visitor contains this. Between slashes it is a regular expression | `"12.50"` or `"/12[.,]50/"` |
| `see` | an AI finds this sentence to be true, by what people can read on the page | `"The order is on its way"` |

- Capital letters and line breaks do not matter for `text`, `not` and `answer`.
- `text` and `not` go by what people can read, so hidden names cannot make a result look better.
- What the visitor says never counts as a proof. For questions there is `answer`, and it only counts for the task itself.
- `url` looks at where the visitor has ended, before `at` opens another page.
- Take an exact check where you can. It costs nothing and always decides the same way.

If a sentence is all you need, `done` can be this sentence. It is the same as `see`:

```json
{
  "goal": "Save the green tea for later.",
  "done": "The wish list shows the green tea"
}
```

### Tasks that are kept back

Fixes that were made for ten tasks should also help with the eleventh. Tasks with `"hold": true` show if they do. The AI that writes the fixes never gets to see their goals, their visits or their pages. If they work better as well, the website has become clearer, and not only fitted to a few examples.

With 6 or more tasks, `unsnag init` keeps back every third one.

## How much is tried

An AI does not do the same thing every time, so one try says little. Three tries per task show most of what is wrong. With more `tries`, small differences can be told from luck. The cost goes up at the same rate.

`rounds` is how often the fixes may be improved. `0` only measures how the website does today. The run stops earlier if everything works, or if the AI has no better idea.

`maxCost` is looked at before every round and before every AI in `also`. The last tries for the final numbers are always made, so a run can cost a little more than this.

## The AIs

`model` is the visitor. A small AI is the better visitor, because it gets stuck where a bigger one only gets slow. `fixer` and `judge` should be strong. If you have no access to Claude, the AI in `model` does everything.

| Name | What it needs |
|---|---|
| `claude-haiku-5-5` and other Claude models | the signed-in `claude` command, `ant auth login`, or `ANTHROPIC_API_KEY` |
| `openai:<model>` | `OPENAI_API_KEY` |
| `gemini:<model>` | `GEMINI_API_KEY` |
| `openrouter:<model>` | `OPENROUTER_API_KEY` |
| `ollama:<model>` | Ollama on your computer |
| `custom:<model>` | `PACENOTE_BASE_URL`, the address of a server that speaks the OpenAI format |

`also` is a list of other AIs that visit before and after. They play no part in making the fixes. So they show if the fixes also help an AI they were not made with:

```json
{ "also": ["openai:<model>", "ollama:<model>"] }
```

## A bigger example

A shop with a database of its own for every copy, a test user and two tasks:

```json
{
  "$schema": "https://raw.githubusercontent.com/Danadev25L/unsnag/v2/schema.json",
  "serve": "cp test/seed.db /tmp/{port}.db && DATABASE=/tmp/{port}.db npm start",
  "enter": "await fetch('/login', { method: 'POST', body: new URLSearchParams({ name: 'test', password: 'test' }) })",
  "maxCost": 5,
  "tasks": [
    {
      "name": "voucher",
      "goal": "I have the voucher code MEND10. Use it for my bag and tell me what I have to pay then.",
      "done": { "at": "/bag", "text": "Voucher MEND10", "answer": "6.03" }
    },
    {
      "name": "not saved",
      "hold": true,
      "goal": "I no longer want the silk thread. Take it off my saved things.",
      "done": { "at": "/saved", "not": "Silk thread" }
    }
  ]
}
```
