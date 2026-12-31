# Changelog

All notable changes stand here. The versions follow [Semantic Versioning](https://semver.org/).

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
