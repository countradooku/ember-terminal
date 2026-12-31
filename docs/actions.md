# Ghostty actions on Linux

This crosswalk covers the action names printed by Ghostty 1.4.0 on Fedora 45. See its [action reference](https://ghostty.org/docs/config/keybind/reference) and the [Hioke guide](../GUIDE.md#configuration) for arguments and defaults. To use an example, put the Hioke value in quotes to the right of a key under `[bindings]`. The table examples need a `[key_tables.demo]` section.

**Mapped** means the core operation is available. **Partial** indicates a difference in behavior or scope. **Platform** marks a toolkit or operating system dependency. **Excluded** identifies an intentional omission.

| Ghostty action | Hioke value | Scope | Notes |
|---|---|---|---|
| `ignore` | `ignore` | Mapped | Consume this key. |
| `unbind` | `unbound` | Mapped | Pass through to the foreground program. |
| `csi` | `csi:1~` | Mapped | Prefix with CSI. |
| `esc` | `esc:b` | Mapped | Prefix with Escape. |
| `text` | `text:hello` | Mapped | Literal UTF-8 after TOML decoding. |
| `cursor_key` | `cursor_key:up` | Mapped | Named directions, Home and End, or a normal and application string separated by a comma. |
| `reset` | `Reset terminal` | Mapped | Reset the focused terminal. |
| `copy_to_clipboard` | `copy_to_clipboard:mixed` | Partial | Plain, HTML, mixed or reconstructed VT styles. See size limits in the guide. |
| `paste_from_clipboard` | `Paste` | Mapped | Checks for multiline input. |
| `paste_from_selection` | `Paste primary selection` | Mapped | Requires primary selection support. |
| `copy_url_to_clipboard` | `Copy link under pointer` | Mapped | Uses the current pointer position. |
| `copy_title_to_clipboard` | `copy_title_to_clipboard` | Mapped | Copy the active pane’s nonempty terminal title. The palette also offers the displayed label. |
| `increase_font_size` | `increase_font_size:1.5` | Mapped | Logical pixels. |
| `decrease_font_size` | `decrease_font_size:1.5` | Mapped | Logical pixels. |
| `reset_font_size` | `Reset font size` | Mapped | Use the configured size. |
| `set_font_size` | `set_font_size:16` | Mapped | 8 to 48 logical pixels. |
| `search` | `search:warning` | Mapped | Uses regular expressions. |
| `search_selection` | `search_selection` | Mapped | Search for selected text. |
| `navigate_search` | `navigate_search:next` | Mapped | Next or previous match in Find. |
| `start_search` | `start_search` | Mapped | Open Find. |
| `end_search` | `end_search` | Mapped | Dismiss Find. |
| `clear_screen` | `clear_screen` | Mapped | Clear screen and history. Ctrl Shift K clears history only. |
| `select_all` | `Select all` | Mapped | Includes history. |
| `scroll_to_top` | `Scroll to top` | Mapped | Oldest retained line. |
| `scroll_to_bottom` | `Scroll to bottom` | Mapped | Follow output. |
| `scroll_to_selection` | `Scroll to selection` | Mapped | Requires a selection. |
| `scroll_to_row` | `scroll_to_row:0` | Mapped | Zero is the oldest retained row. |
| `scroll_page_up` | `Scroll page up` | Mapped | Scroll one page. |
| `scroll_page_down` | `Scroll page down` | Mapped | Scroll one page. |
| `scroll_page_fractional` | `scroll_page_fractional:0.5` | Mapped | Half a page up. |
| `scroll_page_lines` | `scroll_page_lines:-3` | Mapped | Three lines down. |
| `adjust_selection` | `adjust_selection:right` | Mapped | Move the active endpoint. |
| `jump_to_prompt` | `jump_to_prompt:-2` | Mapped | Two earlier prompts. Requires OSC 133. |
| `write_scrollback_file` | `write_scrollback_file:copy` | Partial | Private persistent export. Copy the path. |
| `write_screen_file` | `write_screen_file:open` | Partial | Private persistent export. Open via xdg-open. |
| `write_selection_file` | `write_selection_file:paste` | Partial | Private persistent export. Paste a shell-quoted path. |
| `new_window` | `New window` | Mapped | Same process and configuration. |
| `new_tab` | `New tab` | Mapped | Uses the configured shell. |
| `previous_tab` | `Previous tab` | Mapped | Within this window. |
| `next_tab` | `Next tab` | Mapped | Within this window. |
| `last_tab` | `Last tab` | Mapped | Rightmost or bottom tab. |
| `goto_tab` | `goto_tab:3` | Mapped | Numbered from 1. Clamped to the last tab. |
| `move_tab` | `move_tab:-2` | Mapped | Move left by two, wrapping around. |
| `move_tab_to_new_window` | `Move tab to new window` | Mapped | Keep the live PTYs. |
| `toggle_tab_overview` | `Toggle tab overview` | Mapped | Searchable thumbnail grid. |
| `prompt_surface_title` | `Rename pane` | Mapped | Edit pane title. |
| `prompt_tab_title` | `Rename tab` | Mapped | Edit tab label. |
| `prompt_window_title` | `Rename window` | Mapped | Edit window title. |
| `set_surface_title` | `set_surface_title:Tests` | Mapped | An empty argument clears the override. |
| `set_tab_title` | `set_tab_title:Build` | Mapped | An empty argument clears the override. |
| `set_window_title` | `set_window_title:Project` | Mapped | An empty argument clears the override. |
| `new_split` | `new_split:auto` | Mapped | Also accepts left, right, up and down. |
| `goto_split` | `goto_split:next` | Mapped | Also accepts previous and four directions. |
| `goto_window` | `goto_window:previous` | Mapped | Within this instance. Desktop focus rules apply. |
| `toggle_split_zoom` | `Toggle pane zoom` | Mapped | Zoom or restore the active pane. |
| `toggle_readonly` | `Toggle read-only pane` | Mapped | Restrict input and guard closing. |
| `resize_split` | `resize_split:up,20` | Mapped | Move a divider in pixels. |
| `equalize_splits` | `Equalize splits` | Mapped | Reset divider ratios. |
| `reset_window_size` | `Reset window size` | Mapped | Return to the initial size. |
| `inspector` | `inspector:show` | Partial | Show, hide or toggle. Cell inspection and a bounded control trace. No raw key log. |
| `show_gtk_inspector` | — | Platform | Hioke uses winit and has no GTK widget tree. |
| `show_on_screen_keyboard` | `show_on_screen_keyboard` | Partial | Renew IME input and request KWin activation. No guarantee that the keyboard appears. |
| `open_config` | `open_config:new_window` | Mapped | Use VISUAL or EDITOR. Use os_open for the desktop handler. |
| `reload_config` | `Reload configuration` | Mapped | Some options affect future panes. |
| `close_surface` | `Close pane` | Mapped | Closing the last pane can close a tab or window. |
| `close_tab` | `close_tab:other` | Mapped | Also accepts this and right. Bulk closure asks for confirmation. |
| `close_window` | `Close window` | Mapped | Close the current window. |
| `close_all_windows` | `Close all windows` | Partial | Deprecated no-op in the reference. Hioke asks for confirmation and closes all windows in this instance. |
| `toggle_maximize` | `Toggle maximize` | Mapped | Window manager controls the result. |
| `toggle_fullscreen` | `Toggle fullscreen` | Mapped | Window manager controls the result. |
| `toggle_window_decorations` | `Toggle window decorations` | Mapped | Compositor support varies. |
| `toggle_window_float_on_top` | — | Platform | macOS reference action. |
| `toggle_secure_input` | — | Platform | macOS reference action. |
| `toggle_mouse_reporting` | `Toggle mouse reporting` | Mapped | Temporarily override application mouse capture. |
| `toggle_command_palette` | `toggle_command_palette` | Mapped | Repeat the shortcut to close the palette. |
| `toggle_quick_terminal` | `Toggle quick terminal` | Mapped | Layer shell v4 or X11. Desktop shortcut registration is external. |
| `toggle_visibility` | — | Platform | macOS reference action. |
| `toggle_background_opacity` | `Toggle background opacity` | Mapped | Requires compositor transparency. |
| `check_for_updates` | — | Platform | macOS reference action. |
| `undo` | — | Platform | macOS reference action. Closed PTYs are released in Hioke. |
| `redo` | — | Platform | Paired with undo. |
| `end_key_sequence` | `end_key_sequence` | Mapped | Send the buffered main-table keys except the final trigger. |
| `activate_key_table` | `table:demo` | Mapped | Push a named table. |
| `activate_key_table_once` | `once:demo` | Mapped | Pop after one command or a mismatch. |
| `deactivate_key_table` | `leave` | Mapped | Pop one table. |
| `deactivate_all_key_tables` | `leave_all` | Mapped | Clear the stack. |
| `quit` | `Close all windows` | Partial | Always confirm. Applies to this process. |
| `crash` | — | Excluded | Developer crash trigger omitted. |

## Check this list

From the repository root, run the following command with both executables available.

```sh
python3 tools/action-check.py --ghostty ghostty --hioke target/release/hioke
```

The [check](../tools/action-check.py) compares every reference name and validates the example values through Hioke’s configuration loader. It does not execute the actions. See the [release checks](../BENCHMARKS.md#release-checks-for-090) for the behaviors tested in live windows.
