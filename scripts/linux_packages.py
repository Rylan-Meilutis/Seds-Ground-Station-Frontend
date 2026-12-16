"""Which Linux packaging steps a Linux build runs: `linux=LIST` or GS26_LINUX_PACKAGES.

LIST is comma-separated: appimage, deb, rpm, arch, flatpak; or `all` (the
default: every step, each skipped with a warning when its tool is missing) or
`none` (binary only, no packages). A named list is strict: a chosen step whose
tool is missing fails the build instead of being skipped. The argument wins
over the environment variable.
"""
from __future__ import annotations

import os
from typing import Callable, Mapping, NamedTuple, Optional

STEPS = ("appimage", "deb", "rpm", "arch", "flatpak")
ENV = "GS26_LINUX_PACKAGES"
VALID_TEXT = "appimage, deb, rpm, arch, flatpak, or all / none"


class LinuxPackaging(NamedTuple):
    steps: tuple[str, ...]
    # True for a named list: a chosen step whose tool is missing is an error.
    strict: bool
    # Where the selection came from, for messages.
    source: str


DEFAULT = LinuxPackaging(STEPS, False, "default")


def parse(value: str, source: str = "linux=") -> LinuxPackaging:
    """Parse LIST; raises ValueError naming the valid steps."""
    names = [part.strip().lower() for part in value.split(",")]
    names = [name for name in names if name]
    if not names:
        raise ValueError(f"{source} needs a list of Linux packaging steps: {VALID_TEXT}")
    unique = list(dict.fromkeys(names))
    if "all" in unique or "none" in unique:
        if len(unique) > 1:
            raise ValueError(f"{source}: 'all' and 'none' cannot be combined with other steps ({value!r})")
        if unique[0] == "all":
            return LinuxPackaging(STEPS, False, source)
        return LinuxPackaging((), True, source)
    unknown = [name for name in unique if name not in STEPS]
    if unknown:
        raise ValueError(f"{source}: unknown Linux packaging step(s) {', '.join(unknown)}; valid: {VALID_TEXT}")
    return LinuxPackaging(tuple(step for step in STEPS if step in unique), True, source)


def resolve(argument: Optional[str], environ: Optional[Mapping[str, str]] = None,
            label: str = "linux=") -> LinuxPackaging:
    """The argument if given, else GS26_LINUX_PACKAGES if set, else every step."""
    if argument is not None:
        return parse(argument, label)
    environ = os.environ if environ is None else environ
    raw = (environ.get(ENV) or "").strip()
    if raw:
        return parse(raw, ENV)
    return DEFAULT


def describe(selection: LinuxPackaging) -> str:
    steps = ", ".join(selection.steps) if selection.steps else "none (binary only)"
    return f"Linux packaging: {steps} (from {selection.source})"


def run(selection: LinuxPackaging, packagers: Mapping[str, Callable[[bool], bool]]) -> list[str]:
    """Run the chosen packagers in the fixed order; return the steps that built.

    Each packager takes `required` and returns True when it built its package,
    False when it skipped because its tool is missing (only when not required).
    """
    built = []
    for step in selection.steps:
        if packagers[step](selection.strict):
            built.append(step)
    return built
