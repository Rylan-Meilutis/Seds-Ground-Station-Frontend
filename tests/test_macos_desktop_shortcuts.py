"""Opt-in verification of the real native menu in a temporary, offline macOS application."""
import os
from pathlib import Path
import plistlib
import subprocess
import sys
import tempfile
import unittest


class NativeMenuShortcuts(unittest.TestCase):
    @unittest.skipUnless(sys.platform == "darwin" and os.getenv("GS_MACOS_SHORTCUT_TEST_APP"),
                         "requires a built macOS bundle and local Accessibility permission")
    def test_installed_native_menu_has_shortcuts_and_help(self):
        bundle = Path(os.environ["GS_MACOS_SHORTCUT_TEST_APP"]).resolve(strict=True)
        with (bundle / "Contents/Info.plist").open("rb") as file:
            name = plistlib.load(file)["CFBundleExecutable"]
        self.assertEqual(Path(name).name, name)
        program = bundle / "Contents/MacOS" / name
        with tempfile.TemporaryDirectory() as home:
            env = dict(os.environ, HOME=home, TMPDIR=home, CFFIXED_USER_HOME=home)
            child = subprocess.Popen(["/usr/bin/sandbox-exec", "-p",
                                      "(version 1)(allow default)(deny network*)", str(program)],
                                     cwd=home, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            try:
                # Select the process we just started; never select a running app by name.
                script = """
on run arguments
  set targetPid to (item 1 of arguments) as integer
  tell application "System Events"
    repeat 100 times
      if exists (first application process whose unix id is targetPid) then
        tell (first application process whose unix id is targetPid)
          if exists menu bar 1 then exit repeat
        end tell
      end if
      delay 0.1
    end repeat
    tell (first application process whose unix id is targetPid)
      set bar to menu bar 1
      set appMenu to menu 1 of menu bar item 1 of bar
      set settingKey to value of attribute "AXMenuItemCmdChar" of menu item "Settings…" of appMenu
      set editMenu to menu 1 of menu bar item "Edit" of bar
      set searchKey to value of attribute "AXMenuItemCmdChar" of menu item "Find" of editMenu
      set viewMenu to menu 1 of menu bar item "View" of bar
      set reloadKey to value of attribute "AXMenuItemCmdChar" of menu item "Reload" of viewMenu
      set fullKey to value of attribute "AXMenuItemCmdChar" of menu item "Full screen" of viewMenu
      set helpMenu to menu 1 of menu bar item "Help" of bar
      if not (exists menu item "Keyboard shortcuts" of helpMenu) then error "Help entry missing"
      set fullMask to value of attribute "AXMenuItemCmdModifiers" of menu item "Full screen" of viewMenu
      set prefMask to value of attribute "AXMenuItemCmdModifiers" of menu item "Settings…" of appMenu
      return (settingKey & searchKey & reloadKey & fullKey & "/" & prefMask & "/" & fullMask) as string
    end tell
  end tell
end run
"""
                reply = subprocess.run(["/usr/bin/osascript", "-", str(child.pid)], input=script,
                                       text=True, capture_output=True, timeout=25, check=True)
                self.assertEqual(reply.stdout.strip().upper(), ",FRF/0/4")
            finally:
                child.terminate()
                child.wait(timeout=10)
