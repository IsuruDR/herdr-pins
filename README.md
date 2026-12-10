# herdr-pins

A plugin for [Herdr](https://herdr.dev). Select a block of text with the mouse, press one key, and the block stays in a pane on the right. The focus stays in the pane you work in.

```
+------------------------------------+---------------------------+
| work pane (focus stays here)       | herdr-pins                |
|                                    | [x] drrs-v2 certificate   |
| > _                                |                           |
|                                    | [ ] S3 NoSuchKey: retry   |
|                                    |     the upload after the  |
|                                    |     bucket fix            |
+------------------------------------+---------------------------+
```

We made it for long agent sessions. You get a list early, for example 11 triage items, and then you work on the items one at a time. Without a pin you scroll far up each time to read the list again.

## What you need

- Herdr 0.9.0 or later, on macOS or Linux. Windows is not supported. We tested it with Herdr 0.9.0 and 0.9.5.
- A Rust toolchain (`cargo`), to build the plugin.
- A clipboard tool: `pbpaste` on macOS (it comes with the system), `wl-paste` on Wayland or `xclip` on X11.
- `ui.copy_on_select = true` in the Herdr configuration. This is the default.

## Set it up with an AI agent (Manual steps below)

If you use a coding agent such as Claude Code or Codex, give it this prompt. It does the three setup steps for you and asks before it changes your Herdr configuration.

````text
Set up the Herdr plugin herdr-pins on this computer.
Repository: https://github.com/IsuruDR/herdr-pins

Rules:
- Run each command and read its output before you go to the next step.
- If a step fails, stop and show me the output. Do not try a workaround.
- Do not change ~/.config/herdr/config.toml before I say yes in step 5.
- Do not restart Herdr and do not stop a Herdr session.

Steps:
1. Check the requirements. Stop and tell me what is missing if a check fails.
   - `herdr --version` must print 0.9.0 or later.
   - `cargo --version` must work.
   - A clipboard tool must exist: `pbpaste` on macOS, `wl-paste` or `xclip` on Linux.
2. Get the code. If this folder is not already a clone of the repository,
   ask me where to put it, then run `git clone` with the repository URL.
3. In the repository folder, run `cargo build --release`.
   The file `target/release/herdr-pins` must exist after the build.
4. In the repository folder, run `herdr plugin link "$PWD"`.
   Then run `herdr plugin list`. The output must show `isurudr.pins (Pin) enabled`.
5. Key bindings. Read ~/.config/herdr/config.toml and list the keys that are
   already in use. Propose these three bindings, with other keys if one is in use:

   [[keys.command]]
   key = "prefix+a"
   type = "plugin_action"
   command = "isurudr.pins.add"
   description = "pin the selection"

   [[keys.command]]
   key = "prefix+f"
   type = "plugin_action"
   command = "isurudr.pins.focus"
   description = "focus the pins"

   [[keys.command]]
   key = "prefix+shift+a"
   type = "plugin_action"
   command = "isurudr.pins.clear"
   description = "clear the pins of this tab"

   Show me the lines you want to add and wait for my yes. Then add them to
   the end of the file and run `herdr server reload-config`.
6. Tell me how to try it: I select some text with the mouse in a Herdr pane
   and press the key for `isurudr.pins.add`. A pane with the text opens on the right.
   Do not run a plugin action yourself, because it opens a pane in my session.
7. Report: the Herdr version, the folder of the repository, the three keys,
   and each step that you did not do.
````

## Setup

Three steps: build, link, bind the keys.

**1. Build the plugin.** Run this in the folder of this repository:

```
cargo build --release
```

**2. Link it to Herdr.** `herdr plugin link` does not build, so do step 1 first.

```
herdr plugin link "$PWD"
```

Check that Herdr sees it:

```
herdr plugin list
```

The list must show `isurudr.pins (Pin) enabled`.

**3. Bind the keys.** herdr-pins does not change your Herdr configuration. Add these lines to `~/.config/herdr/config.toml`:

```toml
[[keys.command]]
key = "prefix+a"
type = "plugin_action"
command = "isurudr.pins.add"
description = "pin the selection"

[[keys.command]]
key = "prefix+f"
type = "plugin_action"
command = "isurudr.pins.focus"
description = "focus the pins"

[[keys.command]]
key = "prefix+shift+a"
type = "plugin_action"
command = "isurudr.pins.clear"
description = "clear the pins of this tab"
```

Then load the configuration again:

```
herdr server reload-config
```

`prefix` is your Herdr prefix key. None of these three keys is a Herdr default. Choose other keys if you already use them.

## Try it in one minute

You can do this before you bind the keys.

1. In a Herdr pane, print some lines:

   ```
   printf 'first item\nsecond item\nthird item\n'
   ```

2. Drag over the three lines with the mouse to select them.
3. Pin them. Press `prefix+a`, or run this command in the same pane:

   ```
   herdr plugin action invoke isurudr.pins.add
   ```

The pin pane opens on the right and shows the three lines. You continue to type in the left pane.

## How to use it

```
 drag-select  -->  prefix+a  -->  the block is a new pin at the top of the pin pane
 click the first row of a pin, the one with the [ ] box  -->  the pin is marked as done, and you type on in your pane
```

| You want to | Do this |
|---|---|
| Pin a block | Select it with the mouse, press `prefix+a` |
| Mark a pin as done | Click the first row of the pin, the one with the `[ ]` box, in the pin pane |
| Remove the mark | Click that first row again |
| Use the keyboard in the pin pane | Press `prefix+f` |
| Go back to your pane | Press Esc |
| Remove all pins of the tab | Press `prefix+shift+a`. The pin pane asks `Clear all 5 pins?`. Press `y` for yes. Any other key or a click is no. The pane stays open |

One selection makes one pin, with one check box. Text that a pin of the tab already holds is not pinned a second time, so a second press of `prefix+a` adds nothing. The newest pin is at the top. After `prefix+a`, the pin pane moves its cursor to the new pin, or to the pin that already holds the text, and scrolls to it. For two pins, select and pin two times. To check off items one at a time, pin each item as its own pin. A selection in copy mode works too.

The pin pane lays the text out again for its width. The lines of a paragraph are joined and wrapped at words. A table drawn with box characters is drawn again to fit. A table that cannot fit shows each row as `Header: value` lines. The pin keeps the text as you selected it.

Keys in the pin pane, after `prefix+f`:

| Input | What it does |
|---|---|
| Up, Down, `j`, `k` | Move the cursor to the next or the previous pin |
| Space | Mark or unmark the pin under the cursor |
| `x` | Remove the pin under the cursor |
| Esc | Send the focus back to the pane you came from |
| `q` | Close the pin pane and keep the pins. The next `prefix+a` opens the pane again with them |
| Click on the first row of a pin (the row with the box) | Mark or unmark that pin, then send the focus back |
| Click on the other rows of a pin | Move the cursor to that pin, then send the focus back |
| Mouse wheel | Scroll the pins. Use it to read a pin that is taller than the pane. If the wheel moved the focus to the pin pane, the focus goes back |

A marked pin shows `[x]` and all its text is dim. The pin under the cursor has a thin bar at the left edge of the pane. One empty row separates two pins. The pin pane stays open when no pin is left, and shows a hint. Only `q` closes it.

## What stays, and where

- Pins stay until you remove them.
- Each tab has its own pins. Each Herdr session has its own pins too, so two sessions never share them.
- After a Herdr restart, the pin pane opens again in each tab that had one, with all its pins. The focus stays where it was. The pane can be in a different place in the layout than before.
- If you closed the pin pane by hand before the restart, it stays closed. The next pin in that tab opens it again.

## Settings

The pin pane is 35 percent as wide as the pane you pinned from. To change it, create `config.toml` in the folder that this command prints:

```
herdr plugin config-dir isurudr.pins
```

```toml
width_percent = 35
```

`width_percent` accepts 10 to 90. Any other value, or a file that is not valid TOML, gives the default of 35.

## Remove it

```
herdr plugin unlink isurudr.pins
```

Then remove the three key bindings from `~/.config/herdr/config.toml`.

## Where it falls short

- herdr-pins reads the clipboard. Herdr clears a mouse selection when you press a key, before the plugin runs, so the clipboard is the only place where the selection still is. If you copy other text between the selection and the key, that text is pinned. The real fix needs a change in Herdr: a way to give the selection to a plugin.
- The pin keeps the text as you selected it, and a mouse selection can end with a part of the next line.
- The pin pane joins two lines of a paragraph when the first line was full, because the source pane wrapped there. It can join two lines that were separate when both nearly fill the source pane. Only tables drawn with box characters are drawn again. A Markdown table written with `|` and `-` stays plain text.
- Two Herdr clients on the same session share the pin pane of a tab. The pane that Esc returns to is the one that `prefix+f` remembered last, from any client. If no client used `prefix+f`, it is the pane of the first pin.
- After a restart, a tab whose remembered pane is gone gets no pin pane. Its pins stay, and the next pin in that tab opens the pane again.
