# The two bots

They live in `src/ui/tests/bots.rs` and use the whole window with the same messages a pointer and a keyboard make, on a make-believe mouse. After everything they do they look whether it can be drawn, read, undone and stored, and whether it comes to rest.

- **person** does what people do, at a person's pace, in six window sizes, and checks that each click did what it says. `every_corner` opens every menu with every other.
- **breaker** clicks, drags, types, resizes and unplugs at random. A round always repeats from its number.

```sh
cargo test bots                                    # a second or two of each
BOT_SEEDS=1200 cargo test bots::breaker            # about half a minute
BOT_FIRST=40692 BOT_SEEDS=1 cargo test bots::breaker   # one round again
BOT_SCRIPT=file cargo test bots::person            # writes down what it did, to play it in a real window
```

## Flaws they found, 2026-12-26

| Flaw | Found by | Now |
|---|---|---|
| The last action of every open group stayed half faded | picture of the real window | fixed, and the bots look for it |
| "Show all labels" in the menu and in the settings pulled one animation back and forth for ever | breaker | fixed |
| New macro, Undo, Redo: the wrong macro was chosen, and the next click changed that one | person | fixed |
| Names with emoji, and copies of long names, were cut short on the mouse | breaker | fixed: the field stops at what the mouse keeps |
| A drag that ended where it began left an undo step that did nothing | breaker | fixed |
| DPI levels came from where they stood long ago and crossed each other | breaker | fixed |
| In very small windows words lay on each other | breaker | fixed: everything gets smaller instead |
| A dragged action slid over a message and their words mixed | breaker | fixed: the message leaves |
| In a small window, words of the Lights menu and the bottom menu cross while both move | breaker | fixed: the bottom menu slides over the other |
| Profile names cross for a moment when a profile is added | breaker | fixed: each tab starts where the one before it ends |
| After 100 changes a changed button no longer flashed | reading the code | fixed |
| Typing in a DPI level and then clicking another could choose the wrong one | reading the code | fixed |
