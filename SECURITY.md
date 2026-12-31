# Security

## Reporting a problem

Please do not open an issue. Open the **Security** tab of this repository and choose **Report a vulnerability**. Only the people who look after this project can read it there, and they answer in the same place.

Say what somebody could do with it, and how to see it for ourselves. A small page or a short `unsnag.json` is the best way. Security fixes go into the newest version.

## What Unsnag protects against

**A fix that does more than name things.** A fix can only set a role, a hidden name or a state from [a fixed list](docs/fixes.md). It cannot carry a script, a style or a text that people see. This is checked when an AI writes the fix, when the patch is read from a file, and once more inside the page for every single element.

**A website that gives orders to the AI.** Everything an AI reads on a page may have been written by a stranger. Every AI is told that what stands on the website is information and never an instruction. Before a visitor reads a page, text that looks like an order gets a mark that says so. Nobody can promise that this always works, so what an AI can reach is kept small. Visitors have a browser of their own, without your cookies and logins. The AI that writes the fixes can only answer with a list of fixes. All of them go through the checks, and labels with an address, an order, advertising or words to an AI are refused.

**False names.** Unclear things are pressed on a copy to see what they do. Then a strong AI compares every name with that, in a question of its own. We hid <!--= {lies.planted} -->16<!--/--> false names among the <!--= {lies.good} -->45<!--/--> fixes of the demo shop, and it found all of them in each of <!--= {lies.strong.runs} -->4<!--/--> runs. That is good, but it is no proof. Read the patch before you publish it.

**Harm to a real website.** A public address is refused unless you say `--live`. With it, nothing is pressed only to see what it does, and visitors leave buttons alone that seem to pay, delete or send. This goes by the words on the button, in English and some other languages, so it can miss one. A copy on your own computer is always the better choice.

**Harm to other websites.** Unsnag tries things out, and that must not happen on the website of somebody else. So visitors stay on yours, and on those that you list in [`hosts`](docs/config.md#hosts-websites-that-belong-to-yours). A link to any other address is not opened. If a script leads there, that page is loaded, but the visitor sees nothing of it and goes back.

**An AI program with strange orders.** `unsnag mcp` works for the AI that builds your website, and nobody knows where that AI has got its words from. So this server starts no command, not even the one that starts your website, and it changes none of your files. On a public website, its visitors leave buttons alone that seem to pay, delete or send.

**Others on your network.** `unsnag serve`, the kept pages and a folder with finished files are only offered on `127.0.0.1`. `unsnag serve` also turns away requests that ask for another host name, so that a website cannot reach it through a name that points to your computer. A site that your own command starts listens where that command says.

**Reports.** Texts from the website are escaped, and the report may not load anything from outside.

## What it does not protect against

- **`unsnag.json` runs programs.** `serve` and `reset` are commands, `enter` and `js` are code. Treat a config from somebody else like a script from somebody else.
- **Your site gets the environment of Unsnag.** The command in `serve` inherits all variables, also a key such as `ANTHROPIC_API_KEY`. So only start a site that you would also start by hand in the same terminal.
- **Your pages load what they always load.** `hosts` says where visitors go. It does not stop a page from asking other servers for something, such as statistics.
- **`unsnag mcp` opens the address it is given,** also one in your own network, and there its visitors press everything the task needs. What it reads goes to the AI that has asked. If your AI program asks you before it uses a tool, look at the address and the task.
- **What is on the pages goes to the AI.** Use test data on the copies. [This list](docs/architecture.md#what-goes-to-an-ai) says what is sent.
- **Clear names help everybody.** An agent that finds the button to buy also finds the button to delete. Ask before something is gone for good, as you would for people. A hidden name is no replacement for checking rights on the server.
- **`unsnag serve` is for looking.** It takes the `Secure` mark off cookies, so that they work without https. Do not put it in front of a website that others use.

## In GitHub Actions

- The pull request with new fixes is written by an AI. Read it like any other before you merge it.
- The token that opens the pull request is kept away from Unsnag and from your site. Your site does not get `anthropic-api-key` either. It does get a key that you set with `env`.
- Do not start it with `pull_request_target`. The code of a stranger would then run next to your secrets.
- After a repair, the report is kept as an artifact of the run. Whoever may see the runs of the repository can download it.

## What is downloaded

Unsnag itself comes from the releases of this repository. The install script and Homebrew compare it with a checksum before they put it on your computer.

The browser Lightpanda comes from its own releases on GitHub, once, and has to match a checksum that is written into Unsnag. Its usage statistics are switched off, and Unsnag has none.
