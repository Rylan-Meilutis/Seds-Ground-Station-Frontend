# Desktop keyboard shortcuts

| Action | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Settings | App menu, ⌘, | File → Settings | File → Preferences. GNOME uses Ctrl+, and KDE uses Ctrl+Shift+,. Other desktops use the menu. |
| Reload | ⌘R | Ctrl+R or F5 | Ctrl+R or F5 |
| Close active window | ⌘W | Ctrl+W or system Alt+F4 | Ctrl+W |
| Quit | ⌘Q | Closing the last window exits | Ctrl+Q |
| Find an existing search field | ⌘F | Ctrl+F | Ctrl+F |
| Sidebar pages 1–9 | ⌘1–9 | Ctrl+1–9 | Ctrl+1–9 |
| Full screen | Control+⌘F | F11 | F11 |
| Keyboard shortcuts | Help menu, or ? | Help menu, or ? | Help menu, or ? |

The first nine pages in your sidebar have number shortcuts in sidebar order.
If Replay is one of them, shortcut help also shows its name and current number.

Esc exits a document-fullscreen graph or closes the shortcut list. Other
dialogs retain their own close and cancellation handlers. While typing in
an editable field, page shortcuts leave the field’s keystrokes untouched.
The shortcut layer sends no station requests. Opened views keep their existing read behavior.
No shortcut or menu entry sends a command, ABORT included: `tests/test_desktop_shortcuts_no_commands.py` holds them to local actions and to the Settings opener and sidebar links.

Enter or Space on a command button that has the keyboard focus sends that command exactly as a click does: the same press rules, the station's confirmation dialog when it asks for one, and the station's checks. This is not a shortcut, and no key pressed anywhere else sends a command. In every confirmation dialog **Cancel** has the focus when it opens, so Enter right away cancels; Esc cancels too. This applies to every target with a keyboard (web, desktop, and a tablet or phone with a keyboard). `tests/test_keyboard_command_send.py`, `tests/action-confirm-browser.mjs` and the native test `actual_native_focused_key_press_opens_the_station_confirmation_like_a_click` hold this.

Windows handles Alt+F4 for the active window. On Linux the app uses the
requested F11 full-screen binding; KDE's general shortcut list also defines
Ctrl+Shift+F for fullscreen. The preferences accelerator follows the current
desktop environment when it is recognized.

The native macOS menu keeps the system’s editing, close, hide and quit roles.
[Apple keyboards](https://developer.apple.com/design/human-interface-guidelines/keyboards/)

Windows menu and accelerator conventions follow Microsoft’s references.
[Keyboard accelerators](https://learn.microsoft.com/en-us/windows/apps/develop/input/keyboard-accelerators)
[System accelerators](https://learn.microsoft.com/en-us/windows/win32/menurc/about-keyboard-accelerators)

Linux menu conventions use the desktop’s own reference.
[GNOME keyboard reference](https://developer.gnome.org/hig/reference/keyboard.html)
[KDE Human Interface Guidelines](https://develop.kde.org/hig/powerful_when_needed/)
[KDE standard shortcuts](https://api.kde.org/kstandardshortcut.html)

For a macOS build, run the opt-in platform test on its host with the built
bundle path in `GS_MACOS_SHORTCUT_TEST_APP`. It starts only that executable,
with a temporary home and outbound network denied, and reads the menus
through macOS Accessibility. The process running the test needs permission
from System Settings to inspect its test window.

```sh
python3 -m unittest tests.test_macos_desktop_shortcuts
```
