"""Test the current-user shortcut artwork in both Windows installer flows."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import build

ROOT = Path(__file__).resolve().parents[1]
CHOICES = ("station", "light", "dish", "pad", "mono", "ubseds")


class WindowsIconPackaging(unittest.TestCase):
    def test_each_catalog_ico_is_staged_for_installed_links(self):
        with tempfile.TemporaryDirectory() as name:
            exe = Path(name) / "app.exe"
            exe.write_bytes(b"fixture")
            with patch.object(build, "_find_windows_app_exe", return_value=exe):
                temporary, payload, _ = build._stage_windows_app_payload(ROOT, None, False)
            with temporary:
                folder = payload / "app-icons"
                self.assertTrue(folder.is_dir(), "missing installed shortcut artwork")
                for choice in CHOICES:
                    self.assertEqual((folder / f"{choice}.ico").read_bytes(),
                                     (ROOT / "icons" / "app" / choice / "icon.ico").read_bytes())

    def test_both_installers_use_the_current_users_application_menu(self):
        with tempfile.TemporaryDirectory() as name:
            work = Path(name)
            nsis = work / "package.nsi"
            build._write_windows_nsis_script(nsis, work, work / "icon.ico", work / "package.exe")
            source = nsis.read_text()
            self.assertIn("$SMPROGRAMS", source)
            self.assertIn("FileWriteUTF16LE", source)
            self.assertIn("Call un.RemoveInstalledMenuLink", source)
            self.assertNotIn('Delete "$DESKTOP', source)
            self.assertNotIn("CreateShortcut", source.split("SectionEnd")[1])
            self.assertIn("menu.path", source)
            self.assertIn("app-icons", source)
            for writer in (build._write_windows_install_script, build._write_windows_uninstall_script):
                path = work / "package.ps1"
                writer(path)
                source = path.read_text(encoding="utf-8-sig")
                self.assertIn('GetFolderPath("Programs")', source)
                self.assertNotIn("Join-Path $env:ProgramData", source)
            self.assertNotIn("Remove-Item $startMenuDir -Recurse", source)
            self.assertIn("Get-FileHash -LiteralPath $shortcut", source)
            install = work / "install.ps1"
            build._write_windows_install_script(install)
            script = install.read_text(encoding="utf-8-sig")
            self.assertIn("menu.path", script)
            self.assertIn("desktop.path", script)
            self.assertIn('[Text.Encoding]::Unicode', script)
            self.assertIn('Copy-Item -LiteralPath', script)


    def test_iexpress_installs_the_application_when_shell_automation_is_disabled(self):
        with tempfile.TemporaryDirectory() as folder:
            script = Path(folder) / "install.ps1"
            build._write_windows_install_script(script)
            source = script.read_text(encoding="utf-8-sig")
        setup = source.index("Expand-Archive")
        attempt = source.index("try {", setup)
        automation = source.index("New-Object -ComObject WScript.Shell", attempt)
        warning = source.index("} catch {", automation)
        registration = source.index('New-Item -Path "HKCU:', warning)
        self.assertLess(setup, attempt)
        self.assertIn("Write-InstallLog", source[warning:registration])
        self.assertIn("[System.Windows.Forms.MessageBox]::Show", source[warning:registration])
        self.assertNotIn("throw", source[warning:registration])

    def test_optional_shortcut_failure_follows_native_window_and_taskbar_application(self):
        adapter = (ROOT / "src/native_app_icon/desktop.rs").read_text()
        selection = adapter.split("fn set(window:", 1)[1].split("pub(crate) fn apply", 1)[0]
        large = selection.index("window.set_taskbar_icon")
        self.assertIn("atomic_write(&file, id.as_bytes())", selection[:large])
        self.assertIn("window.set_window_icon", selection[:large])
        self.assertNotIn("launcher(home, id, &image)", selection[large:])
        dispatch = (ROOT / "src/native_app_icon/mod.rs").read_text()
        self.assertLess(dispatch.index("desktop_app_icon::apply(icon.id)"),
                        dispatch.index("desktop_app_icon::sync_windows_shortcuts().await"))
        self.assertIn("spawn_blocking", adapter)
        self.assertIn("The window icon changed", adapter)
        self.assertIn("std::thread::Builder::new()", adapter)
        launcher = (ROOT / "src/native_app_icon/windows_launcher.rs").read_text()
        self.assertNotIn("std::process", launcher)
