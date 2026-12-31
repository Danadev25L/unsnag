# Contributing

Thank you for looking into this. Small, clear changes are the easiest to take in. For something larger, please open an issue first, so that nobody works for nothing.

## Set it up

You need [Rust](https://rustup.rs) 1.95 or newer.

```sh
cargo run -- scan example.com    # builds it, and gets the browser Lightpanda the first time, about 90 MB
cargo test
```

No test asks a real AI, so they cost nothing and need no key. A stand-in in `tests/fake.rs` gives the answers.

```sh
cargo test --test runtime                 # one file
cargo test --test runtime neighbour       # one test
TEST_BROWSER=chrome cargo test            # in Chrome instead of Lightpanda
```

GitHub also runs `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`.

The library below, with the browser and the AIs, is [Pacenote](https://github.com/Danadev25L/pacenote). Cargo gets it by itself.

[docs/architecture.md](docs/architecture.md) says what each file does. [docs/decisions.md](docs/decisions.md) says why it is built this way.

## What a change has to keep

- **People never notice a fix.** Nothing may change the text, the look, the focus or the clicks of a website.
- **The list of what a fix may set is short on purpose.** To add something to it, change `src/patch.rs` and `js/runtime.js` together. The first one judges the patch, the second one judges every element again inside the page. Say in the pull request what goes wrong without it.
- **No answer of an AI is believed.** What an AI writes is checked by code or by a visit before it counts.
- **The numbers stay fair.** Tasks that are kept back never reach the AI that writes the fixes. The last numbers come from new tries.
- **Nothing a website says becomes a command.** Text from a website is escaped before it goes into a report, a pull request or a file.

If you change what an AI is told, or how the fixes are checked, a green test run is not enough. Run `cargo run --release -- demo --fresh` before and after, and put both results into the pull request. With `--fresh`, the second run does not begin with the fixes of the first one. One run costs about <!--= ${shop.dollars} -->$0.89<!--/--> with Claude.

## Style

- Rust the way `cargo fmt` writes it. JavaScript only for what runs inside a website, in `js/`. A new dependency needs a very good reason. If `Cargo.lock` has changed, run `node ship/licenses.mjs`. It writes the licenses into `THIRD-PARTY.txt` again.
- Comments are short and say why. What the code does should be clear from the code.
- Messages and docs are in plain English with short sentences. Say what happened and what one can do now.
- Numbers come with how they were measured.

## Pictures, numbers and the PDF

`docs/numbers.json` holds the measured numbers. This command draws the pictures, puts the numbers into the Markdown files and makes the PDF. It is a script of its own and needs Node.js 22 or newer and Chrome.

```sh
node docs/make.mjs
node docs/make.mjs shop=unsnag-demo/.unsnag/result.json    # takes over the numbers of a new demo run first
```

## A release

`ship/release.sh` builds the program for all systems, packs it, and tries it the way people get it. It publishes nothing, and says at the end what is left to do. It runs on a Mac and needs `rustup`, `zig` and `cargo-zigbuild`, and Docker for the tries on Linux. On GitHub, a tag such as `v2.1.0` does the same and puts it online.

## A site on which Unsnag does badly

Such reports help the most. `unsnag scan <site> --json` and the task from your `unsnag.json` are usually enough. Look through both before you post them: they contain parts of the website.

For a security problem, see [SECURITY.md](SECURITY.md) and do not open an issue.
