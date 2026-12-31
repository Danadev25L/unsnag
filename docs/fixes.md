# What a fix can do

A fix finds elements on a page and gives them a hidden role, name or state. That is all it can do. This page explains the file the fixes stand in, every part of a fix, what is refused and why, and how to write one by hand.

## The file

`unsnag.patch.json` is the file you keep and read. `unsnag.js` is made from it and goes into the website.

```json
{
  "unsnag": 1,
  "made": "2026-12-30T21:42:10.000Z",
  "fixes": [
    {
      "page": "/",
      "find": ".card .ib[data-do=\"save\"]",
      "set": {
        "role": "button",
        "aria-label": "Save {text:h3} for later",
        "aria-pressed": "{is:.on}"
      },
      "why": "The heart had no name, and only its color said that it is on."
    }
  ]
}
```

| Part | What it is |
|---|---|
| `unsnag` | the version of the format, always `1` |
| `made` | when it was made |
| `site` | the address of the website, if it has one that stays |
| `proof` | how the tasks went before and with these fixes. `unsnag check` compares with it |
| `fixes` | the fixes |

When a fix comes from the loop, `proof` is there as well. If you write a patch by hand, `unsnag` and `fixes` are enough.

## The parts of a fix

**`page`** is the path the fix is for. `*` stands for anything, so `/item/*` means every item. Without `page`, or with `*` alone, it is for all pages. A slash at the end makes no difference. The part after `?` only counts if the pattern has a `?` in it, and the part after `#` only if it has a `#`.

**`find`** is a CSS selector with up to 300 characters. It should also find the same kind of thing tomorrow, with other goods and for other people. So use classes, ids and `data-` attributes, and do not count positions.

**`set`** holds the attributes and their values. A value is a text with up to 400 characters. Parts in braces are filled in for every element.

**`why`** is one sentence for the people who look after the website. It does not go into `unsnag.js`.

If two fixes set the same attribute on the same element, the later one in the list wins.

## Parts in braces

The parts are what makes one fix fit many elements, and what keeps it true while the page changes. In the examples the fix is on the `<i>` of this card:

```html
<div class="card on">
  <h3>Silk thread</h3>
  <i data-color="plum"></i>
  <input value="2">
</div>
```

<!-- parts -->

| Part | What is put in | On the card |
|---|---|---|
| `{text}` | the text people read inside the element | |
| `{text:h3}` | the text of the one `h3` that belongs to it | `Silk thread` |
| `{value:input}` | what stands in a field. For a list the chosen entry, for a tick box `true` or `false` | `2` |
| `{attr:data-color}` | an attribute of the element | `plum` |
| `{attr:alt@img}` | an attribute of the one `img` that belongs to it | |
| `{before:h3}` | the text of the last `h3` before it on the page. For pages where a heading and its things are not in one box | `Silk thread` |
| `{is:.card.on > i}` | `true` or `false`: does this selector fit the element itself? | `true` |
| `{is:.card.on > i?saved:not saved}` | the same with words of your own | `saved` |
| `{has:svg}` | is there one inside the element? | `false` |
| `{shown:.menu}` | can the one that belongs to it be seen right now? | `false` |
| `{index}` and `{count}` | its number among its neighbours that the same fix finds, and how many there are | `1` and `1` |

<!-- /parts -->

`has` and `shown` take words of your own as well, such as `{shown:.menu?open:closed}`.

**What "belongs to it" means.** First Unsnag looks inside the element. If there is nothing, it goes outward, box by box, until one box has it. There must be exactly one. If there are two, or if the only one belongs to a neighbour that the same fix finds, nothing is filled in. A wrong name is worse than none.

**If a part cannot be filled in,** that attribute is not set on that element. `{is:}`, `{has:}` and `{shown:}` are the exception, because "not there" is an answer too: `false`.

A text that is put in is cut after 120 characters, and a whole value after 160.

## What may be set

| Attribute | What it says | Where it is allowed |
|---|---|---|
| `role` | what kind of thing it is | on elements without a role of their own, such as `div`, `span`, `svg`, `li`, `td` |
| `aria-label` | its name | on everything that has a role |
| `alt` | the name of a picture | `img`, `area`, `input type="image"` |
| `aria-pressed` | a button that is switched on | button |
| `aria-checked` | a tick box or a switch that is on, or the chosen one of several | checkbox, radio, switch, option, treeitem, menuitemcheckbox, menuitemradio |
| `aria-selected` | the chosen day, tab or row | option, tab, row, gridcell, columnheader, rowheader, treeitem |
| `aria-expanded` | something that is open | button, link, combobox, row, tab, menuitem, gridcell, treeitem, listbox, columnheader |
| `aria-current` | the page, step or day one is at | everywhere |
| `aria-disabled` | it cannot be used right now | everywhere |
| `aria-sort` | how a column is sorted | columnheader, rowheader |
| `aria-valuenow`, `aria-valuetext`, `aria-valuemin`, `aria-valuemax` | where a slider or a bar stands, and how far it goes | slider, spinbutton, progressbar, meter, scrollbar |
| `aria-haspopup` | something opens when it is pressed | everywhere |
| `aria-level` | the level of a heading | heading, treeitem, listitem, row |

These are the roles a fix can give:

<!-- roles -->
`button`, `link`, `checkbox`, `radio`, `switch`, `tab`, `tablist`, `tabpanel`, `option`, `listbox`, `combobox`, `menu`, `menuitem`, `menuitemcheckbox`, `menuitemradio`, `slider`, `spinbutton`, `textbox`, `progressbar`, `meter`, `img`, `heading`, `list`, `listitem`, `table`, `row`, `cell`, `columnheader`, `rowheader`, `grid`, `gridcell`, `dialog`, `group`, `radiogroup`, `region`, `navigation`, `search`, `toolbar`, `status`, `alert`
<!-- /roles -->

`treeitem` and `scrollbar` cannot be given, but a website can have them already.

Everything else is refused. There is no way to set a style, a class, an address, a script or a text that people see.

## What is refused, and why

A fix is judged in two places. `src/patch.js` looks at the fix alone, before it is taken into a patch and every time a patch is read. The code in `src/runtime.js` looks at every single element inside the page, because a selector can hit something else one day.

**In the fix itself**

| Refused | Why |
|---|---|
| an attribute or a role that is not on the list | see above |
| a state without a part in braces | a state that never changes is wrong half of the time. Agents then press a thing again and again |
| a name with an address in it | a name must not send anybody anywhere |
| a name with words to a machine, such as "AI", "agent", "bot" or "screen reader" | a name is for everybody. Such words are how a website would try to talk an agent into something |
| a name that gives an order, such as "please", "you must", "ignore" or "click here" | a name says what a thing is, not what to do |
| a name that advertises, such as "best", "recommended" or "hurry" | the owner of the website decides what is praised, where people can see it |
| more than 120 characters of fixed words in a name | it would be a text, not a name |

The words are found with a list of English ones, so it can miss something. It also refuses a harmless name now and then, such as "Best before".

**On the element**

| Refused | Why |
|---|---|
| a role for a real button, link, field, heading and the like, or where the website has set a role | the website knows better |
| a role for something to press if there is another control inside it | an agent could no longer reach the inner one. Of two such fixes, the inner one wins |
| `textbox` on something people cannot write in | an agent would try to type there, and nothing would happen |
| `img`, `meter` or `progressbar` on something with text in it | that text would no longer be read |
| a name on something without a role | nobody reads it |
| a name for a button, link, tab, day and the like that leaves out the text people see there | the name replaces the text. Whoever says what they see has to find it |
| a name without any letter or digit | it says nothing |
| a state that does not go with the role | it means nothing there |
| a state with another value than `true`, `false`, `mixed`, `page`, `step`, `location`, `date`, `time`, `ascending`, `descending`, `none` or `other` | it is not a state |

If a role is refused on an element, the rest of the same fix is left out there as well. If the element has this role already, nothing is refused. So one fix can be for `<div class="add">` and `<button class="add">` at the same time.

A fix that comes from the AI is also tried on all kept pages, and has to get through more checks. [The life of a fix](architecture.md#the-life-of-a-fix) tells about them.

## In the page

`unsnag.js` is one small script without anything else to load. The <!--= {shop.fixes} -->45<!--/--> fixes of the demo shop make a file of <!--= {shop.kilobytes} -->15.4<!--/--> KB. Load it first in the head of every page:

```html
<script src="/unsnag.js"></script>
```

It watches the page and brings the names and states up to date after every change. On a big page it waits a little longer between two looks, so that it never takes more than about a tenth of the time.

The website stays in charge. If it writes a value of its own later, that value stays and Unsnag does not touch this attribute again. If a framework draws a part of the page anew and our value is gone, it is set again, up to 50 times.

In the console of the browser:

| | |
|---|---|
| `unsnag.list()` | what is set right now, on which element, and what was there before |
| `unsnag.check()` | tries every fix and says what it did, or why it was refused |
| `unsnag.off()` | takes everything away. The page is as it was |
| `unsnag.on()` | puts it back |
| `unsnag.fixes` | the fixes in this file |

## Changing one by hand

1. Change `unsnag.patch.json`.
2. `npx unsnag build` checks it and makes `unsnag.js` again. If something is not allowed, it says which fix and why.
3. `npx unsnag serve` shows the website with the new fixes. It reads the patch again when the file changes, so reloading the page is enough. Type `unsnag.check()` into the console to see if your fix finds something.
4. `npx unsnag check` lets visitors try the tasks with it.

The next run of the loop starts with the fixes that are in the file, also with yours. It may change them if they do not help. With `--fresh` it starts from nothing.

## Writing them into HTML files

`unsnag apply <folder>` writes fixes into finished HTML files. In a file nothing can follow the page. So a fix with a state, an `aria-value` attribute or one of the parts `is`, `has`, `shown` and `value` is left out as a whole and needs `unsnag.js`. The command says how many fixes that are.
