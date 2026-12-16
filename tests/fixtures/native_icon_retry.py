"""Exercise a rejected and repeated Settings choice in a disposable Linux profile.

The GTK accessibility harness supplies navigation, keyboard selection and screenshots.
The fixture launches the normal installed app with loopback-only networking.
"""
from collections import Counter
import json
import os
from pathlib import Path
import subprocess
import time


def field_pixels(picture, crop):
    raw = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", str(picture), "-vf", crop, "-frames:v", "1",
        "-f", "rawvideo", "-pix_fmt", "rgb24", "-threads", "1", "-",
    ])
    return list(zip(raw[0::3], raw[1::3], raw[2::3]))


def theme_arrow_gap(short_label, long_label):
    """Use the short label to locate the arrow in both equal-width fields."""
    def ink_columns(sample):
        picture, (x, y, width, height), foreground = sample
        inner_width = width - 6
        pixels = field_pixels(picture, f"crop={inner_width}:{height - 12}:{x + 3}:{y + 6}")
        return {i % inner_width for i, pixel in enumerate(pixels)
                if sum(abs(channel - target) for channel, target in zip(pixel, foreground)) < 120}

    assert short_label[1][2] == long_label[1][2]
    short_ink = ink_columns(short_label)
    arrow_start = max(short_ink)
    while arrow_start - 1 in short_ink:
        arrow_start -= 1
    long_ink = ink_columns(long_label)
    assert any(abs(col - arrow_start) <= 1 for col in long_ink)
    text_end = max(col for col in long_ink if col < arrow_start - 1)
    gap = arrow_start - text_end - 1
    assert gap >= 4, f"Theme label needs space before the arrow, measured {gap} pixels"
    return gap


def theme_select_contrast(picture, box, foreground):
    x, y, width, height = box
    # Omit the frame, outline and the arrow at the far end of the field.
    crop = f"crop={width - 32}:{height - 12}:{x + 6}:{y + 6}"
    colors = Counter(field_pixels(picture, crop))
    background = colors.most_common(1)[0][0]
    assert colors[foreground] >= 5, f"Theme text {foreground} missing from the captured field"
    def luminance(rgb):
        values = [v / 255 for v in rgb]
        linear = [v / 12.92 if v <= .04045 else ((v + .055) / 1.055) ** 2.4 for v in values]
        return sum(w * value for w, value in zip((.2126, .7152, .0722), linear))
    a, b = sorted((luminance(foreground), luminance(background)))
    ratio = (b + .05) / (a + .05)
    assert ratio >= 4.5, f"Theme select contrast {ratio:.2f}:1 from {foreground} on {background}"
    return ratio


def verify(access):
    output = Path(os.environ["NATIVE_ICON_OUT"])
    profile = Path(os.environ["XDG_DATA_HOME"])
    preference = profile / "gs26/app-icon-choice"
    lock = preference.with_name("app-icon-choice.lock")
    launcher = profile / "applications/ubseds-groundstation.desktop"
    original_entry = launcher.read_bytes()
    receipt = {}

    def record(key, value):
        receipt[key] = value
        (output / "retry.json").write_text(json.dumps(receipt, indent=2) + "\n")

    roles = ["toggle button", "push button", "button"]

    def tile(name):
        return access.wait_until(lambda: next((node for node in access.nodes(access.Atspi.get_desktop(0))
            if node.get_role_name() in roles and node.get_name() == name), None))

    def pressed(name):
        return tile(name).get_state_set().contains(access.Atspi.StateType.PRESSED)

    def keys(*values):
        subprocess.run(["xdotool", "key", "--clearmodifiers", *values], check=True)

    def screenshot(window, name):
        access.screenshot(output / (name + ".png"), win=window)

    def run(phase, inspect, overrides=None, expect_enabled=True):
        env = dict(os.environ, GDK_BACKEND="x11", GTK_A11Y="atspi", NO_AT_BRIDGE="0")
        env.update(overrides or {})
        with (output / (phase + ".log")).open("w") as log:
            app = subprocess.Popen([os.environ["NATIVE_ICON_EXE"]], env=env, stdout=log, stderr=log)
            try:
                window = access.open_general(phase)
                picker = tile("Ground station")
                access.wait_until(lambda: picker.get_state_set().contains(access.Atspi.StateType.ENABLED) == expect_enabled)
                picker.get_component_iface().scroll_to(access.Atspi.ScrollType.ANYWHERE)
                picker.get_component_iface().grab_focus()
                time.sleep(.4)
                inspect(window, picker)
            finally:
                app.terminate()
                try:
                    app.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    app.kill()
                    app.wait()

    def retry(window, picker):
        record("initial_window", access.icon_hash(window))
        # The sidecar is ours in this newly created profile. Make a write fail
        # while preserving a readable, unmodified system preference.
        assert not preference.exists() and lock.is_file()
        reserved = lock.with_suffix(".test-backup")
        lock.rename(reserved)
        lock.mkdir()
        try:
            assert pressed("Ground station")
            keys("Tab", "Tab")
            dish = tile("Dish and planet")
            access.wait_until(lambda: dish.get_state_set().contains(access.Atspi.StateType.FOCUSED))
            keys("space")
            time.sleep(.6)
            record("refusal_preserved_default", not preference.exists()
                   and launcher.read_bytes() == original_entry
                   and access.icon_hash(window) == receipt["initial_window"]
                   and pressed("Ground station") and not pressed("Dish and planet"))
            record("focus_after_refusal", dish.get_state_set().contains(access.Atspi.StateType.FOCUSED))
            assert receipt["refusal_preserved_default"]
            screenshot(window, "refused")
        finally:
            lock.rmdir()
            reserved.rename(lock)

        keys("Return")
        try:
            access.wait_until(lambda: preference.is_file() and preference.read_text() == "dish")
        except RuntimeError as error:
            raise AssertionError("Selecting the same icon again after refusal must retry the device change") from error
        access.wait_until(lambda: pressed("Dish and planet"))
        assert receipt["focus_after_refusal"], "The chooser must retain keyboard focus after a refusal"
        record("retry_window", access.icon_hash(window))
        assert receipt["retry_window"] != receipt["initial_window"]
        assert "com.ubseds.gs26.choice.dish" in launcher.read_text()
        screenshot(window, "retried")

    def restore(window, picker):
        record("relaunched_window", access.icon_hash(window))
        assert receipt["relaunched_window"] == receipt["retry_window"]
        assert pressed("Dish and planet")
        picker.get_component_iface().grab_focus()
        keys("space")
        access.wait_until(lambda: preference.read_text() == "station")
        access.wait_until(lambda: launcher.read_bytes() == original_entry)
        assert access.icon_hash(window) == receipt["initial_window"]
        record("restored_default", True)
        screenshot(window, "restored")
        theme_fields = {}
        for theme in ("default", "light"):
            if theme == "light":
                preset = access.find(["Theme preset", "Theme Preset"], ["combo box"])
                preset.get_component_iface().scroll_to(access.Atspi.ScrollType.TOP_EDGE)
                time.sleep(.3)
                access.pick(preset, "Down Down")
                store = profile / "gs26/storage.json"
                access.wait_until(lambda: str(json.loads(store.read_text()).get("gs_theme_preset", "")).strip('"') == "light")
            for width, height in ((320, 568), (375, 812), (430, 932), (1280, 800)):
                subprocess.run(["xdotool", "windowsize", "--sync", window, str(width), str(height)], check=True)
                time.sleep(.3)
                first = tile("Ground station").get_component_iface()
                first.grab_focus()
                first.scroll_to(access.Atspi.ScrollType.TOP_EDGE)
                time.sleep(.35)
                access.screenshot(output / f"grid-{theme}-{width}.png", width, height, window)
                if width == 320:
                    field = access.find(["Theme preset", "Theme Preset"], ["combo box"]).get_component_iface()
                    field.scroll_to(access.Atspi.ScrollType.TOP_EDGE)
                    time.sleep(.3)
                    box = field.get_extents(access.Atspi.CoordType.SCREEN)
                    photo = output / f"theme-{theme}-{width}.png"
                    access.screenshot(photo, width, height, window)
                    foreground = (15, 23, 42) if theme == "light" else (237, 243, 255)
                    theme_fields[theme] = (photo, (box.x, box.y, box.width, box.height), foreground)
                    record(f"theme_contrast_{theme}", theme_select_contrast(*theme_fields[theme]))
        record("theme_arrow_gap", theme_arrow_gap(theme_fields["light"], theme_fields["default"]))


    run("initial", retry)
    other = output / "another-device"
    env = {}
    for key in ("HOME", "XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME"):
        path = other / key
        path.mkdir(parents=True, mode=0o700)
        env[key] = str(path)
    second_pref = Path(env["XDG_DATA_HOME"]) / "gs26/app-icon-choice"
    second_pref.mkdir(parents=True)

    def read_again(window, picker):
        assert access.icon_hash(window) == receipt["initial_window"]
        assert not any(pressed(n) for n in ("Ground station", "Ground station, light", "Dish and planet", "Launch pad", "One colour", "UB SEDS"))
        retry_read = access.find(["Try again"], ["push button", "button"])
        screenshot(window, "unreadable")
        second_pref.rmdir()
        access.activate(retry_read)
        access.wait_until(lambda: pressed("Ground station"))
        assert not second_pref.exists() and preference.read_text() == "dish"
        record("second_profile_read_recovered_without_writing", True)

    run("other-device", read_again, env, expect_enabled=False)
    run("relaunch", restore)
