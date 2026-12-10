# Draft for a Herdr GitHub Discussion

Post this in https://github.com/herdrdev/herdr/discussions under your own name. Herdr takes feature requests only as Discussions, and its rules say an agent must not open one. Change the words so they are yours. Add the plugin link when the repository is public.

---

**Title:** Let a plugin act on a mouse selection (my case: pin a block beside the pane)

**The problem**

In a long agent session I get a list early, for example 11 items from a triage. Then I work on the items one at a time, and each time I scroll far up to read the list again. I want to select the block with the mouse, pin it, and keep it in a pane on the right while I continue to type in the pane I was in.

**What I built**

A plugin, `herdr-pins`: <link>. I select text, press a key, and the text goes to a plugin pane on the right, opened with `--no-focus`.

**Where it does not fit**

The plugin cannot get the mouse selection, so it reads the clipboard:

- A plugin action that is bound to a key gets `selected_text` only for a copy mode selection. For a mouse selection, the key press clears the selection before the action runs.
- There is no selection event that a plugin can listen to.
- A plugin cannot add an entry to the right-click pane menu, and it cannot show a control near the selection.

The clipboard works, but it is a guess. If I copy other text between the selection and the key, the wrong text is pinned. The `herdr-peek` plugin (discussion #6264) watches the clipboard for the same reason.

**What I ask for**

One way for a plugin action to get a mouse selection. Any of these is sufficient for my case:

1. Keep the mouse selection alive until the bound plugin action has its `selected_text`.
2. Let a plugin action show in the right-click menu when a selection exists. Discussions #1672 and #5552 ask for plugin actions in that menu.
3. A selection event with the pane id and the text.

A pin button near the selection would be the best form for me, but the first option already removes the clipboard guess.

I can test a preview build with the plugin.
