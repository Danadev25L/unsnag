# Contributing

Thank you for looking into this. Small, clear changes are the easiest to take in. For something larger, please open an issue first, so that nobody works for nothing.

## Set it up

You need Node.js 22 or newer. On Windows, use WSL.

```sh
npm install
npx pacenote install     # gets the browser Lightpanda, about 90 MB, once
npm test
```

There is no build step. The files in `src/` are the ones that run. `npm run types` makes the TypeScript types from the JSDoc comments.

No test asks a real AI, so they cost nothing and need no key. A stand-in in `test/fake.mjs` gives the answers.

```sh
node --test test/runtime.test.mjs                                    # one file
node --test --test-name-pattern="neighbour" test/runtime.test.mjs    # one test
TEST_BROWSER=chrome npm test                                         # in Chrome instead of Lightpanda
```

[docs/architecture.md](docs/architecture.md) says what each file does. [docs/decisions.md](docs/decisions.md) says why it is built this way.

## What a change has to keep

- **People never notice a fix.** Nothing may change the text, the look, the focus or the clicks of a website.
- **The list of what a fix may set is short on purpose.** To add something to it, change `src/patch.js` and `src/runtime.js` together. The first one judges the patch, the second one judges every element again inside the page. Say in the pull request what goes wrong without it.
- **No answer of an AI is believed.** What an AI writes is checked by code or by a visit before it counts.
- **The numbers stay fair.** Tasks that are kept back never reach the AI that writes the fixes. The last numbers come from new tries.
- **Nothing a website says becomes a command.** Text from a website is escaped before it goes into a report, a pull request or a file.

If you change what an AI is told, or how the fixes are checked, a green test run is not enough. Run `node bin/unsnag.js demo --fresh` before and after, and put both results into the pull request. With `--fresh`, the second run does not begin with the fixes of the first one. One run costs about <!--= ${shop.dollars} -->$0.89<!--/--> with Claude.

## Style

- Plain JavaScript modules with JSDoc types. A new dependency needs a very good reason.
- Comments are short and say why. What the code does should be clear from the code.
- Messages and docs are in plain English with short sentences. Say what happened and what one can do now.
- Numbers come with how they were measured.

## Pictures, numbers and the PDF

`docs/numbers.json` holds the measured numbers. This command draws the pictures, puts the numbers into the Markdown files and makes the PDF. It needs Chrome or Chromium.

```sh
node docs/make.mjs
node docs/make.mjs shop=unsnag-demo/.unsnag/result.json    # takes over the numbers of a new demo run first
```

## A site on which Unsnag does badly

Such reports help the most. `unsnag scan <site> --json` and the task from your `unsnag.json` are usually enough. Look through both before you post them: they contain parts of the website.

For a security problem, see [SECURITY.md](SECURITY.md) and do not open an issue.
