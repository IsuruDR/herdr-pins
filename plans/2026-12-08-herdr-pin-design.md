# herdr-pins: pin a selected block beside the work pane

In a long agent session we get a list early, for example 11 triage items, and then work on the items one at a time. To see the list again we scroll far up. Claude Code in the terminal has no pin feature, and Herdr has none.

We build a Herdr plugin, `herdr-pins`. We select a block with the mouse, press one shortcut, and the block stays in a pane on the right. The focus stays in the work pane.

```
+------------------------------------+---------------------------+
| work pane (focus stays here)       | pin pane                  |
|                                    | PIN 1                2/11 |
| > _                                |  [x] drrs-v2 certificate  |
|                                    |  [x] S3 NoSuchKey         |
|                                    |  [ ] GISB messages        |
|                                    | PIN 2                0/4  |
+------------------------------------+---------------------------+
```

## What we build

One Rust binary, `herdr-pins`, with five subcommands. A manifest, `herdr-plugin.toml`, declares three of them as plugin actions, one as a plugin pane and one as a startup hook. The plugin needs Herdr 0.9.0 or later.

| Subcommand | Declared as | What it does |
|---|---|---|
| `add` | Action | Reads the selected text, appends a pin to the pin file of the tab, and opens the pin pane if the tab has none |
| `focus` | Action | Stores the current pane as the work pane, then moves the focus to the pin pane |
| `clear` | Action | Removes all pins of the tab and closes the pin pane |
| `view` | Pane | Draws the stack of pins, redraws when the pin file changes, and reacts to keys and mouse |
| `restore` | Startup hook | After a Herdr start, puts the viewer back in each tab that has a stale pin pane and pins |

The user binds keys to the actions in `~/.config/herdr/config.toml` with `[[keys.command]]` and `type = "plugin_action"`. The README gives the lines. The plugin does not edit the Herdr configuration.

## Flow of a pin

```
 user                 Herdr                    herdr-pins add            pin file          herdr-pins view
  |  drag to select     |                           |                      |                    |
  |-------------------->| copies the selection      |                      |                    |
  |                     | to the clipboard          |                      |                    |
  |  pin shortcut       |                           |                      |                    |
  |-------------------->| runs the action --------->|                      |                    |
  |                     |                           | read the clipboard   |                    |
  |                     |                           | append pin --------->|                    |
  |                     |<-- open pin pane, split   |                      |                    |
  |                     |    right, no focus        |                      |                    |
  |                     |    (first pin only)       |                      |                    |
  |                     |---------------------------------- start -------------------------->   |
  |                     |                           |                      |<--- watch, redraw -|
  |  continues to type in the work pane             |                      |                    |
```

## Where the text comes from

A key press clears a mouse selection before Herdr runs the plugin action (`src/client/shell/input.rs:657` in Herdr 0.9.5). So the `selected_text` field of `HERDR_PLUGIN_CONTEXT_JSON` is empty for a mouse selection. It is only filled for a selection made in copy mode.

Herdr copies a mouse selection to the clipboard when `ui.copy_on_select` is true, which is the default. So `add` takes the text in this order:

```
selected_text present in the plugin context?
   |-- yes --> use it                       (copy mode selection)
   |-- no  --> read the clipboard           (mouse selection)
                 |-- empty or no clipboard tool --> exit with an error, no pin
```

This is a workaround and it has a cost: if we copy other text between the selection and the shortcut, that text is pinned. The Discussion to Herdr asks for the real fix.

The clipboard tool is `pbpaste` on macOS, and `wl-paste` or `xclip` on Linux. Windows is not supported.

## Pin file

Each Herdr tab has one pin file: `$HERDR_PLUGIN_STATE_DIR/sessions/<session key>/tabs/<tab id>.json`. Herdr creates the state directory and keeps it across updates.

The state directory is one folder for the plugin, for all Herdr sessions, and a tab id such as `w1:t1` exists in every session. So the path has a session key. The session key is the value of `HERDR_SOCKET_PATH` with each character that is not an ASCII letter, a digit or a hyphen replaced by `_`. Every part of the plugin gets this variable: an action, the viewer and the startup hook. A session keeps its socket path across a restart, so its pins stay with it.

```json
{
  "pins": [
    {
      "id": 1,
      "created_at": "2026-12-08T10:15:00Z",
      "source_pane_id": "p12",
      "lines": [
        { "text": "1 drrs-v2 certificate", "marked": true },
        { "text": "2 S3 NoSuchKey", "marked": false }
      ]
    }
  ],
  "work_pane_id": "p12"
}
```

- A pin keeps the text as lines, because a mark belongs to a line.
- `source_pane_id` is the pane the text came from. The first version only stores it. The jump to the original place uses it later.
- `work_pane_id` is the pane the viewer sends the focus back to. `focus` stores the pane it came from. `add` stores the pane it ran in when no work pane is stored, so a click or Esc returns the focus after the first pin.
- `add`, `focus`, `clear` and `view` all write this file. Each write takes a lock file, reads the newest content, changes it, writes a temporary file and renames it. So the viewer never reads half a file and no change is lost.
- A pin id is the highest id in the file plus one. The number of a pin that stays never changes. The id of the highest pin is free again after its unpin, and `clear` starts the ids at 1 again.

## Viewer

The viewer is a small terminal program. It uses `crossterm` for raw mode, keys and mouse, and `notify` to watch the pin file. It draws with plain text, so the drawing function is testable without a terminal: it takes the pins, the cursor, the scroll offset and the pane size, and returns the lines to show.

| Input | Effect |
|---|---|
| Up, Down, `j`, `k` | Move the cursor line |
| Space | Mark or unmark the line under the cursor |
| `x` | Unpin the pin under the cursor |
| Esc | Return the focus to the work pane |
| Mouse click on a line | Mark or unmark that line, then return the focus to the work pane |
| Mouse wheel | Scroll the stack, then return the focus to the work pane if the wheel moved it to the pin pane |

A marked line shows as `[x]` with dim text. Each pin has a header with its number and its count of marked lines. When the last pin is removed, the viewer exits and Herdr closes the pane.

The viewer sets its width one time after it starts with `herdr pane resize`, because `herdr plugin pane open` has no ratio flag in 0.9.0. The pin pane opens as an even split of the work pane, and the viewer resizes it to 35 percent of that split by default. This is 35 percent of the tab only when the work pane fills the tab. A `width_percent` value in `$HERDR_PLUGIN_CONFIG_DIR/config.toml` changes it.

## Focus

`add` opens the pane with `--no-focus`, so a pin never takes the focus.

A mouse click in the pin pane moves the focus there, because Herdr focuses a pane on a click. The viewer then sends the focus back with the socket method `pane.focus` and the stored `work_pane_id`. If no work pane is stored, or that pane is closed, the focus stays in the pin pane.

The spike on Herdr 0.9.0 proved that `pane.focus` from a plugin pane moves the focus, also directly after a click.

A wheel event gets the same treatment as a click. After it scrolls, the viewer reads which pane has the focus. If that is the pin pane, the viewer sends the focus back to the work pane. A scroll of the pin list must not take the keyboard away from the work pane.

## After a Herdr restart

Herdr restores the layout after a restart, but it does not start the program of a plugin pane again. The pin pane comes back with its label and a plain shell in it. The spike on Herdr 0.9.0 showed this.

The manifest has a `[[startup]]` entry that runs `herdr-pins restore`. Herdr runs a startup hook one time after the server starts.

```
 Herdr starts
      |
      v
 Herdr restores the layout: the pin pane is back as a plain shell
      |
      v
 Herdr runs the startup hook: herdr-pins restore
      |
      v
 for each pane with the pin label:
      close it --> its tab has pins? --yes--> open a new pin pane, no focus change
                                     --no---> nothing more
```

- After a restart, every pane with the pin label is stale, so `restore` does not check if a viewer runs in it.
- The hook gets the ids of the focused pane and tab only. `restore` reads the full pane list to find the pin panes of all tabs, and it takes the work pane of a tab from the pin file of that tab.
- `restore` closes the stale pane with `herdr pane close`. `herdr plugin pane close` does not know a restored pane.
- `restore` does not touch a tab that has no pane with the pin label. If we closed the pin pane by hand before the restart, it stays closed, and the next `add` opens it.
- The new pin pane opens beside the stored work pane. Its place in the layout can be different from the place before the restart.
- If no work pane is stored, or the stored work pane does not exist any more, `restore` closes the stale pane and opens nothing. The pins stay in the file, and the next `add` opens the pin pane. A pin pane beside another pane would send the focus to a pane that is gone.
- If the close fails or the pin file cannot be read, `restore` opens nothing for that tab, reports the tab, and continues with the other tabs. It exits with an error when it reported a tab.

## Tradeoffs we took

- **Clipboard and not a selection event.** Herdr has no selection event and no way to add a button. The clipboard works today on 0.9.0 with the default configuration.
- **One pane with a stack, not one pane for each pin.** The layout changes one time, and four pins do not make four small panes.
- **A file for each tab of each session.** Pins belong to one task, and one task is one tab. A file survives a Herdr restart and needs no daemon.
- **A startup hook, not a server of our own.** Herdr tracks the panes and the pin file tracks the pins. The only missing step after a restart is to start the viewer again, and the startup hook of Herdr does that. A process of our own would need the same hook to start.
- **Rust.** One binary with a fast start, and the same language as Herdr. The cost is a build step: `herdr plugin install` runs `cargo build --release`, so the user needs a Rust toolchain.
- **Lines, not Markdown.** The pin holds the text as the terminal showed it. Wrapped lines and drawn tables stay as they are. We do not parse them.

## Not in the first version

- **Jump to the original place.** The idea: at pin time, find the pinned text in `herdr pane read --source recent-unwrapped` and store the line offset, then call `pane.scroll` on the source pane. It needs its own spike.
- **The pin button on a selection.** This needs a change in Herdr. We ask for it in a Discussion.
- **Windows.**

## Risks

- **The startup hook.** The spike proved on Herdr 0.9.0 that the hook runs at a server start, that the restored panes exist when it runs, that `herdr pane close` closes the restored shell pane, and that a plugin pane opens from the hook with no focus change. Two cases were not tested: a server start with no client attached, and a restart with several tabs or workspaces. The end-to-end check covers a restart with pins in two tabs.
- **Tab and pane ids.** The spike showed that a tab and its panes keep their ids after a restart on 0.9.0, so the pin file of a tab and its `work_pane_id` stay valid. The new pin pane gets a new id.
- **Version gap.** The installed Herdr is 0.9.0 and the source we read is 0.9.5. The spike runs each Herdr call that the design uses against the installed binary. We build and test on 0.9.0. Before the end-to-end check is complete, we update Herdr to the newest release and run the check again. The README names both tested versions.
- **Two clients on one session.** Two Herdr clients on the same tab share one pin pane and one pin file. This is correct, but `work_pane_id` is then the pane of the last client that used `focus`, or of the first `add` when no client used `focus`.

## How we verify

- `cargo test`, `cargo clippy -- -D warnings` and `cargo fmt --check` pass.
- Unit tests cover the pin file (append, mark, unpin, clear, two writers at the same time, a damaged file) and the drawing function (one pin, many pins, a marked line, a pane that is too short, scroll).
- End to end in a live Herdr session:
  1. `herdr plugin link <worktree>`.
  2. Select text in a pane, then `herdr plugin action invoke isurudr.pins.add`.
  3. `herdr pane list` shows the pin pane, and its `focused` field still marks the work pane. `herdr pane current` cannot show this, because it reports the pane that ran the command.
  4. `herdr pane read <pin pane>` shows the pinned text.
  5. Repeat for a second pin, a mark, an unpin and `clear`.
  6. Pin again in two tabs, restart Herdr, and check that the pin pane shows the pins with no action from us and that the focus is in the work pane.
  7. Turn the mouse wheel over the pin pane, then type. The text goes to the work pane.
