# Unsnag on MiniWoB++

[MiniWoB++](https://github.com/Farama-Foundation/miniwob-plusplus) is a public collection of 130 small web pages for testing agents. Each has one task, such as choosing a date or writing a mail. We did not make these pages, so they show whether Unsnag also helps where we could not prepare anything.

## Run it

You need Node.js 22 or newer and [access to Claude](../README.md#sign-in). The benchmark is not part of the npm package, so clone the repository:

```bash
git clone https://github.com/Danadev25L/unsnag
git clone --depth 1 https://github.com/Farama-Foundation/miniwob-plusplus
cd unsnag
npm install
```

Try it with three pages first. This took 162 AI calls, $0.31 and 2 minutes:

```bash
node bench/miniwob.mjs ../miniwob-plusplus/miniwob/html --out trial --rounds 1 \
  --pages click-tab-2,social-media,choose-date-nodelay
```

This is the whole run:

```bash
node bench/miniwob.mjs ../miniwob-plusplus/miniwob/html --out miniwob-results
```

<!-- miniwob-cost -->
Our run on December 31, 2026 took 6,379 AI calls and 66 minutes. The `claude` command reported $18.39. Since then Unsnag asks this command in a cheaper way, so expect about half of that.
<!-- /miniwob-cost -->

You can stop with Ctrl+C at any time. Every page is written down as soon as it is finished, and the same command goes on from there. When everything is finished, it only prints the result.

## What happens

1. **First look.** An AI visitor tries every page twice. If both tries work, the page needs no help and is left out.
2. **Fixes.** Unsnag works on each of the other pages as if it were a website of its own. A number, the seed, decides what a page shows and what its task is. The AI that writes the fixes gets seeds 1 and 2. Seeds 3 and 4 are kept from it.
3. **Count.** New visitors try all four seeds with the fixes. Pages where no fix was found are tried again as well, so that luck counts the same on all pages.

A try has 12 steps at most. The clock of the pages is switched off. At the end a page only says that the task is over, not how it went.

`ascending-numbers`, `drag-cube` and `hover-shape` do not start in Lightpanda. They are left out and listed in the result.

## Our result

Claude Haiku 5.5 visited, Claude Opus 5.6 wrote and checked the fixes. 127 pages were tried, 59 of them without trouble. On each of the other 68 there were four new tries before and four with the fixes:

| 68 pages with trouble | Before | With the fixes | Steps |
|---|---|---|---|
| Seeds the fixer knew | 29 of 136 | 72 of 136 | 986 → 660 |
| Seeds it never saw | 32 of 136 | 70 of 136 | 999 → 650 |
| All | 61 of 272 | 142 of 272 | 1,985 → 1,310 |

266 fixes on 47 of the 68 pages. If the fixes did nothing, a result this good on the seeds the fixer never saw would come about once in a thousand million times.

<details>
<summary>Every page: tries that worked, of 4</summary>

Pages with a star have no fixes, so every difference there is luck.

- **Better (31):** book-flight-nodelay 0 → 4, choose-date-nodelay 2 → 4, click-button-sequence 1 → 4, click-color 0 → 4, click-dialog-2 3 → 4, click-menu 3 → 4, click-pie 1 → 4, click-pie-nodelay 2 → 4, click-shades 0 → 4, count-shape 0 → 4, drag-circle 0 → 2, drag-single-shape 0 → 1, draw-circle 0 → 1, email-inbox-forward-nl 1 → 4, email-inbox-forward-nl-turk 0 → 4, email-inbox-important 0 → 4, email-inbox-reply 1 → 3, email-inbox-star-reply 0 → 4, focus-text-2 3 → 4, form-sequence 1 → 4, grid-coordinate 0 → 4, hot-cold 0 → 3, odd-or-even 0 → 3, order-food 0 → 3, social-media 0 → 1, social-media-all 0 → 3, social-media-some 0 → 1, tic-tac-toe 0 → 2, use-slider 1 → 4, use-slider-2 0 → 4, visual-addition 0 → 4
- **The same (35):** bisect-angle* 0 → 0, button-delay* 0 → 0, choose-date 4 → 4, circle-center 0 → 0, click-checkboxes-soft* 4 → 4, click-menu-2 1 → 1, click-scroll-list 0 → 0, click-shape* 4 → 4, copy-paste* 0 → 0, copy-paste-2* 0 → 0, count-sides 1 → 1, daily-calendar 1 → 1, drag-box* 0 → 0, drag-items-grid 1 → 1, drag-shapes 0 → 0, drag-shapes-2 0 → 0, draw-line 0 → 0, email-inbox-forward 3 → 3, email-inbox-nl-turk 3 → 3, email-inbox-noscroll* 2 → 2, find-midpoint* 0 → 0, highlight-text* 0 → 0, highlight-text-2* 0 → 0, moving-items* 0 → 0, navigate-tree* 4 → 4, number-checkboxes 0 → 0, resize-textarea 0 → 0, right-angle* 0 → 0, scroll-text-2 0 → 0, sign-agreement* 2 → 2, simon-says* 0 → 0, stock-market 1 → 1, terminal* 0 → 0, text-editor* 0 → 0, text-transform* 4 → 4
- **Worse (2):** choose-list* 4 → 3, drag-items* 3 → 1

</details>

## Options

| Option | What it is |
|---|---|
| `--out <folder>` | where the results go (`miniwob-results`). Another model or other rounds need another folder |
| `--parallel <n>` | questions to the AI at the same time (6) |
| `--pages <a,b,c>` | only these pages, without the first look |
| `--rounds <n>` | how often the fixes of a page may be improved (3) |
| `--model <name>` | the AI that visits (`claude-haiku-5-5`) |

## What you get

The command prints how many pages had trouble, the tries that worked before and after, for the seeds the fixer knew and for those it never saw, the steps, the fixes and the costs. Then it lists every page that got better, stayed the same or got worse.

| File | What is in it |
|---|---|
| `result.json` | all of these numbers |
| `screen.json` | the first look, page by page |
| `run.json` | the settings, and what the run has cost so far |
| `pages/<name>/` | the fixes of one page, with `report.html` and `replays.html` |

If something could not be finished, the command says which pages and why, and ends with exit code 1. After three failed pages in a row it starts no new ones.
