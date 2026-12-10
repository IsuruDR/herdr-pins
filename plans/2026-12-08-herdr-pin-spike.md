# herdr-pin spike findings

Herdr version: herdr 0.9.0. Date: 2026-12-10. Session: `pin-spike` (not the `default` session).

Gate result: passed after one decision. One check, R8, had the fallback "Stop". The user chose option D: the plugin declares a startup hook, and `herdr-pin restore` closes each stale pin pane and opens the viewer again. A second spike (section "Startup hook") proved that on Herdr 0.9.0. Every other check passed. The cleanup of A14 ran after the second spike: the spike folder, the `pin-spike` session and the plugin link `isuru.pin-spike` are gone. The probe code is in the plan, so a new probe can be rebuilt.

| # | Check | Steps | Result | Evidence |
|---|---|---|---|---|
| 1a | `pane.focus` from a plugin pane moves the focus | A7, A8 | pass | `focused before pane.focus=w1:p2`, then an answer with `"type":"pane_info"` and `"pane_id":"w1:p1"`, `"focused":true`, then `focused after pane.focus=w1:p1` |
| 1b | after a mouse click in the pin pane, `pane.focus` moves the focus back | U1 | pass | 6 `Down(Left)` events in the log. Each has `focused before pane.focus=w1:p2` (the click moved the focus to the pin pane) and `focused after pane.focus=w1:p1`. The user saw `after-click` in the left pane (user report, not in the log). |
| 2 | the tab id stays the same after a Herdr restart | A11, U4, A12 | pass | `tabs-before.json` and `tabs-after.json` are identical: one tab, `"tab_id":"w1:t1"`, `pane_count` 2 |
| 3 | `pbpaste` works from an action process, and a mouse selection reaches the clipboard | A5, U3, A9 | pass | A5: `clipboard=Ok(("exit status: 0", "spike clipboard text"))`. A9: `clipboard=Ok(("exit status: 0", "isuru@Isurus-MacBook-Pro-2 ~ % echo after-click\nafter-click\ni"))`. The third line is one stray character: a drag-select can take a partial line. |
| 4 | `plugin pane open --no-focus` leaves the focus in the work pane | A5 | pass | `focused before open=w1:p1`, `focused after open=w1:p1`; the open answer has `"type":"plugin_pane_opened"` and `"focused":false` |
| R1 | a relative command path (`target/release/...`) starts from the plugin folder | A5 | pass | the action ran; the pane `cwd` is `/Users/isuru/.worktrees/herdr-pin/design/spike` |
| R2 | `HERDR_PANE_ID` in the pane process is the new pane's own id | A6 | pass | `HERDR_PANE_ID=w1:p2` in the `== view ==` block |
| R3 | the pane process gets its tab id (`HERDR_TAB_ID` or context `tab_id`) | A6 | pass | `HERDR_TAB_ID=w1:t1`, and the context has `"tab_id":"w1:t1"` |
| R4 | `pane list` shows the plugin pane with its manifest title as `label` | A6 | pass | `w1:p2 tab=w1:t1 focused=false label=pin-spike`; the work pane has `label=null` |
| R5 | `pane resize --direction right --amount 0.15` makes the right pane about 35 percent | A6 | pass, see ruling 1 | the resize answer has `"ratio":0.65`; `w1:p1` width 160, `w1:p2` width 86, area width 246; 86 / 246 = 0.35 |
| R6 | Herdr closes a plugin pane when its process exits | A10 | pass | after `view exits` the second probe pane was no longer in `pane list`, and Herdr moved the focus to `w1:p1` itself |
| R7 | `herdr pane current` reports the caller pane, not the focused pane | A7 | yes | `current_as w1:p1` gave `w1:p1`; `current_as ""` gave the focused pane `w1:p2` |
| R8 | after a restart, the plugin pane is gone, or back and running its command again | A12 | back and not running | `w1:p2` is back with `label=pin-spike` and the same cwd, but with a new `terminal_id` (`term_66234bbc1a6632` before, `term_662351e64b08a2` after). The team lead read the pane with `herdr pane read w1:p2` on the `pin-spike` socket: it shows the prompt `isuru@Isurus-MacBook-Pro-2 spike %`. The count of `== view ==` in the log is 2 before and after, and no `release/pin-spike` process runs. Settled by option D, see "Startup hook". |

State folder of a plugin: `/Users/isuru/.local/state/herdr/plugins/isuru.pin-spike` (pattern: `~/.local/state/herdr/plugins/<plugin id>`, from `HERDR_PLUGIN_STATE_DIR`). The config folder is `/Users/isuru/.config/herdr/plugins/config/isuru.pin-spike`.

## Fallbacks used

- R8, back and not running: the fallback was Stop. The user chose option D, the startup hook with `herdr-pin restore`. H1 to H4 in the section "Startup hook" prove it on Herdr 0.9.0. No other check needs a fallback.

## Ruling 1: the width check of A6

The plan's A6 expects the width after the resize to be about 0.7 times the width before. The spec says the viewer resizes the pin pane to 35 percent of the split. The result is 86 of 246, which is 0.35, so the spec holds and R5 passes. `size()` read at the start of the pane returned the whole tab (246x60), because the pane had no split size yet, so the "before" width of the plan's check was wrong.

## Notes for later tasks

- Task 8: read the pane size only after the resize, never at startup.
- Task 8: the pane gets `Moved` events when mouse capture is on. The viewer must ignore them. A click gives `Down(Left)` then `Up(Left)`.
- Task 8: do not assume a fixed share from a fixed resize amount. In the spike the second plugin pane split `w1:p1` again (layout `p1 99 | p3 98 | p2 49`), and 0.15 then gave a different share. The real plugin opens one pin pane for each tab, so an even split is the normal case, but `resize_for_width` must work from the layout that `pane resize` returns.
- Task 4 and Task 5: a selection from the clipboard can end with a partial line (one stray character in the spike). Pin text is taken as it comes.
- Task 3: the state folder pattern is above. A `pane list` entry has the fields `agent_status`, `cwd`, `focused`, `foreground_cwd`, `label`, `pane_id`, `revision`, `scroll`, `tab_id`, `terminal_id`, `workspace_id`. It has no field for the process name.

## Open item: wheel and focus

The user said after U2: "gives focus to the right pane" (user report) (the user turned the mouse wheel over the right pane and saw the focus there). The log does not settle it: the probe logs 32 `ScrollUp` and 28 `ScrollDown` events and does not log the focus on a wheel event. `pane list` after the steps showed `w1:p1` focused, but the drag-select in U3 (in the left pane) ran after the wheel steps, so that result proves nothing. The log shows only that the pin pane received those wheel events. The focus at those times is not logged. The user saw the focus move to the right pane (user report, not in the log). The spec sentence "Mouse wheel: Scroll the stack" does not say what happens to the focus. The viewer may need to return the focus after a wheel event, as it does after a click. The user decides; no change to the spec or the plan was made.

## Startup hook

Second spike on Herdr 0.9.0, session `pin-spike`. The manifest has `[[startup]]` with `command = ["target/release/pin-spike", "restore"]`. Herdr 0.9.0 accepted the entry at `herdr plugin link`. The `restore` probe logs its environment, finds the panes with the label `pin-spike`, closes each one, and opens the viewer beside the work pane of the same tab with `--no-focus`. A guard makes it do nothing when `HERDR_SOCKET_PATH` is not the `pin-spike` session.

| # | Check | Result | Evidence |
|---|---|---|---|
| H1 | the startup hook runs on 0.9.0 | pass | the log has 2 `== restore ==` blocks: one at the first server start (no pin pane existed; the probe tried 11 times and found none) and one at the restart. Both have `HERDR_PLUGIN_EVENT=startup`. |
| H2 | the restored panes exist when the hook runs | pass | at the restart, the first `pane list` (attempt 1) already held `w1:p1` and `w1:p2` with `label=pin-spike` and a new `terminal_id`. No retry was needed. |
| H3 | the plugin closes the restored shell pane | pass, with `pane close` | `herdr plugin pane close w1:p2` failed: exit 1, `{"error":{"code":"plugin_pane_not_found","message":"plugin pane not found"}}`. `herdr pane close w1:p2` worked: exit 0, `{"id":"cli:pane:close","result":{"type":"ok"}}`. |
| H4 | the plugin opens the viewer from the hook, and the focus stays in the work pane | pass | `plugin pane open ... --target-pane w1:p1 --no-focus` gave exit 0, `plugin_pane_opened`, new pane `w1:p3`, `label=pin-spike`, new `terminal_id`. The `== view ==` count went from 1 to 2. `focused after restore=w1:p1`. The viewer's own resize ran again: ratio 0.65, `w1:p1` width 160, `w1:p3` width 86 of 246 (35 percent). The user reported the viewer text in the right pane after the restart (user report). Only `w1:p1` and `w1:p3` are left in `pane list`: no stale pane remains. |
| H5 | what the hook gets in its environment | see below | |
| H6 | the hook also runs at `herdr plugin link` | no | no `== restore ==` block existed after the link. The log file did not exist until the first server start. |

H5, the environment of the hook: `HERDR_BIN_PATH`, `HERDR_ENV=1`, `HERDR_PLUGIN_ID=isuru.pin-spike`, `HERDR_PLUGIN_EVENT=startup`, `HERDR_PLUGIN_ROOT`, `HERDR_PLUGIN_STATE_DIR`, `HERDR_PLUGIN_CONFIG_DIR`, `HERDR_SESSION=pin-spike`, `HERDR_SOCKET_PATH` (the socket of the session), and `HERDR_PANE_ID=w1:p1`, `HERDR_TAB_ID=w1:t1`, `HERDR_WORKSPACE_ID=w1`. `HERDR_PLUGIN_CONTEXT_JSON` is `{"workspace_id":"w1","workspace_label":"~","workspace_cwd":"/Users/isuru","tab_id":"w1:t1","tab_label":"1","focused_pane_id":"w1:p1","focused_pane_cwd":"/Users/isuru","focused_pane_status":"unknown","invocation_source":"startup","correlation_id":"plugin.startup"}`.

Notes for the plan revision:
- Close a restored pane with `herdr pane close <id>`. `herdr plugin pane close` does not know a restored pane.
- The ids in the hook environment are the focused pane and tab only. `restore` must read `pane list` to find the pin panes of every tab, and must not take `HERDR_PANE_ID` as the work pane of another tab.
- Pane ids come back the same after a restart (`w1:p1` and `w1:p2` in both restarts), so `work_pane_id` in the pin file stays valid. The new viewer pane gets a new id (`w1:p3`).
- At a restart the layout was ready when the hook ran, so `restore` needs no retry loop. When no pane has the pin label, `restore` returns at once.
- The probe ran with a client attached. A server start with no client attached, and a restart with several tabs or workspaces, were not tested.
