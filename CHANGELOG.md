# Changelog

All notable changes stand here. The versions follow [Semantic Versioning](https://semver.org/).

## Not released yet

- The README shows how to choose the page where a task begins.

## 2.0.1

Repairs for slow internet lines and for busy computers. Most of them come with Pacenote 2.0.2. The browser Lightpanda is about 90 MB.

- If the line breaks off while the browser is being downloaded, the next try goes on where it was. Before, it began again from zero.
- An AI that asks `unsnag mcp` before the browser is there gets an answer after 40 seconds: how much has arrived, and that it goes on by itself. Many AI programs stop a tool after a minute and then only show an error.
- `unsnag setup` downloads the browser as well, so that the first question does not have to wait for it.
- In Chrome, a click of a visitor that opens a page is no longer over too early. On a busy computer it could look as if the click had done nothing.

## 2.0.0

Unsnag is one program now, written in Rust. Version 1 was written in JavaScript.

If you use it on the command line, nothing changes. The commands and options, the files and the answers are the same, and `unsnag.json` and `unsnag.patch.json` go on working as they are.

- It no longer needs Node.js. One line installs it, see [the README](README.md#try-it-on-your-website).
- A start takes 6 ms instead of 80, and `unsnag mcp` needs 9 MB of memory instead of 60 while it waits. [How this was measured](docs/decisions.md#one-program-in-rust-not-a-javascript-package).
- There is a program for Windows, with Chrome as the browser. We have not tried it on a real Windows computer yet.
- The GitHub Action is `Danadev25L/unsnag@v2`.
- `unsnag setup` tells your AI programs where this program is, and no longer starts it with `npx`. If you have connected version 1, run it once more.
- `unsnag demo-shop` opens the small shop of the demo, for a look around.
- A new `unsnag.json` gets its `$schema` from this repository. To have it in an older file too, copy the line from [docs/config.md](docs/config.md).
- An address that cannot be one, such as `localhost:99999`, ends with a message. Version 1 said the same and then never ended.
- The library is a Rust crate, see [docs/api.md](docs/api.md). JavaScript that imports `unsnag` stays on version 1.

## 1.0.0

The first version.

- `unsnag scan` lists what AI agents cannot make sense of on a website. It needs no AI.
- `unsnag init` lets an AI write down what people do on a website, and proves each task once.
- `unsnag` sends AI visitors through these tasks, writes fixes for what stops them, checks the fixes, and sends new visitors.
- `unsnag check` tries every task again later. With `--fix` it looks for new fixes when something no longer works.
- `unsnag serve` shows a website with the fixes in it, without changing a file.
- `unsnag apply` writes the fixes that never change into finished HTML files.
- `unsnag build` makes `unsnag.js` again after a change by hand.
- `unsnag demo` shows all of it on a small shop.
- `unsnag mcp` lets Claude Code, Codex, Cursor and other AI programs look for what is unclear on a website while they build it, and send another AI there with a task. `unsnag setup` connects them.
- A GitHub Action checks a website on a schedule and opens a pull request with new fixes.
- What the commands do with a website can also be done from JavaScript, with types for TypeScript.
