"""Frontend CI driver.

`bootstrap`/`build` are build-only CI: Android uses ephemeral development
signing and never production credentials. `candidate` (main's release rows
only) keeps the unsigned build a release of that commit signs and publishes. The `release-*` actions run only in
the tag-triggered release workflow (.github/workflows/release.yml), which is
the one place production signing material (GitHub secrets) is used, and in
the manual promote workflow (.github/workflows/promote.yml), which uses only
the store API keys to move an existing build between testing tracks/groups.
"""
from __future__ import annotations

import argparse
import http.client
import base64
import datetime
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import platform
import plistlib
import re
import secrets
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import tomllib
import urllib.parse
import urllib.request
import urllib.error
import zipfile

ROOT = Path(__file__).resolve().parents[2]
PLATFORMS = json.loads((Path(__file__).parent / "platforms.json").read_text())
RUST = "1.99.0"
# The Dioxus CLI (dx), pinned on its own: CLI-only patch releases (0.7.11,
# 0.7.12) leave the dioxus library crates at the version Cargo.lock resolves.
# The one source of truth: CI bootstrap, the dx cache key and build.py's hints
# read it here; tests keep Dockerfile.builder's ARG DIOXUS_VERSION and the
# README install lines equal to it.
DIOXUS_CLI_VERSION = "0.7.12"
WASM_BINDGEN = {"0.2.130": {
    ("Linux", "x86_64"): ("x86_64-unknown-linux-musl", "9687f3bb551b9f66f37ed32a40d7913a00f7962db653054e56857bc306c3227f"),
    ("Linux", "aarch64"): ("aarch64-unknown-linux-gnu", "cc8dd8e90aa9111758168d30c63a14b7f0276997d9d60d3e160a1fb5e7d3b919"),
    ("Darwin", "aarch64"): ("aarch64-apple-darwin", "b90ddb9357f584b1af897d58ad77e4cce2b48fc17e2a967bc249a87f72809444"),
    ("Darwin", "x86_64"): ("x86_64-apple-darwin", "eb209c115b7cb95832423c1aa3f4d06d6c53f63ef74fc4b6fb79ef0b2eea5f10"),
    ("Windows", "x86_64"): ("x86_64-pc-windows-msvc", "844d23f1b56097549b936dd2e0d561fadebc1e8c9e985d5068b6b919654104ad"),
}}
BINARYEN = {
    ("Linux", "x86_64"): ("x86_64-linux", "2dc9c7813f5375db93d96ead4b78222fcc3e2677bbb832297af4797782a37489"),
    ("Linux", "aarch64"): ("aarch64-linux", "89c07ea56faf38d0fbecf36ca8ec0721756716185f265b568e133d427f299bf8"),
    ("Darwin", "aarch64"): ("arm64-macos", "ad66da82ac13f163e424b1643f16c6dfcccc98b5966296b43e52d3cab04f84a8"),
    ("Darwin", "x86_64"): ("x86_64-macos", "13a9b90be775c6389ce3d1f879cb8627bea56708ba8c122983941d53a8199b95"),
    ("Windows", "x86_64"): ("x86_64-windows", "17a2cbeac6b5693c5fbafab3838d3c65fd9c1eb38b05f5baec6c657e8c84995b"),
}
# Official linuxdeploy release 1-alpha-20251107-1 (GitHub release 260747932),
# a fixed tag whose assets do not change. The moving "continuous" tag was
# rebuilt upstream on 2026-12-01 and broke the byte pin, so CI no longer uses
# it. Hashes equal GitHub's published asset digests; bump only by review.
LINUXDEPLOY_TAG = "1-alpha-20251107-1"
LINUXDEPLOY_RELEASE_ID = 260747932
LINUXDEPLOY = {
    "x86_64": ("linuxdeploy-x86_64.AppImage", "c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d"),
    "aarch64": ("linuxdeploy-aarch64.AppImage", "620095110d693282b8ebeb244a95b5e911cf8f65f76c88b4b47d16ae6346fcff"),
}
# Official latest non-prerelease at source review (2026-11-06), release
# 270526371 / asset 329035725. Pin bytes, never a moving latest download.
BUNDLETOOL = {
    "version": "1.18.3",
    "url": "https://github.com/google/bundletool/releases/download/1.18.3/bundletool-all-1.18.3.jar",
    "sha256": "a099cfa1543f55593bc2ed16a70a7c67fe54b1747bb7301f37fdfd6d91028e29",
    "bytes": 32520401,
}
ANSI = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")
# Upstream Dioxus CLI workspace.rs (0.7.10 through 0.7.12) emits these exact timer messages while
# successful metadata is pending. Preserve and report them separately from
# compiler/tool diagnostics; every other warning remains fatal.
DIOXUS_METADATA_PROGRESS = re.compile(r"^warning: (?:Waiting for cargo-metadata\.\.\.|\(Try (?:[1-9]|[1-9][0-9]|100)\) Taking a while\.\.\.)$")
# AGP's default keep rules and AndroidX consumer rules trigger this exact R8
# forward-compatibility notice during every minified release. Those files are
# generated from Gradle's downloads; the notice needs no action until R8's next
# major version. Rules owned by this repository or any other R8 text stay fatal.
ANDROID_R8_UPSTREAM_RULE_NOTICE = re.compile(
    r"^WARNING: \S*(?:/build/intermediates/default_proguard_files/global/proguard-android(?:-optimize)?\.txt-[0-9.]+"
    r"|/\.gradle-user-home/caches/[0-9.]+/transforms/[0-9a-f]+/transformed/[^/\s]+(?:/proguard\.txt|/lib/META-INF/proguard/[^/\s]+\.pro))"
    r":[0-9]+:[0-9]+-[0-9]+:[0-9]+: R8: The current version of R8 implicitly keeps the default constructor for Proguard configuration rules "
    r"that have no member pattern\. If the following rule should continue to keep the default constructor in the next major version of R8, "
    r"then it must be augmented with the member pattern `\{ void <init>\(\); \}` to explicitly keep the default constructor:$"
)
# bundletool builds the universal APK unsigned on the release path; the
# `--final` step then signs it with the upload key (apksigner) and
# release-verify requires exactly that one signer. Only this exact line, and
# only in a final-signing Android release build, is reported instead of fatal.
BUNDLETOOL_UNSIGNED_INTERMEDIATE = re.compile(
    r"^WARNING: The APKs won't be signed and thus not installable unless you also pass a keystore via the flag --ks\. "
    r"See the command help for more information\.$"
)
# jarsigner signs the Play AAB with the upload key, whose certificate is
# self-signed (Google re-signs the app). It says so under a bare "Warning:"
# header, with a note on the entries it cannot cover. Only that exact block,
# and only in the Play build, is reported instead of fatal: an expiring
# certificate or any other text in the block stays fatal.
JARSIGNER_HEADER = "Warning:"
JARSIGNER_SELF_SIGNED = "The signer's certificate is self-signed."
JARSIGNER_POSIX = ("POSIX file permission and/or symlink attributes detected. These attributes are ignored when signing "
                   "and are not protected by the signature.")
# Xcode 27's own build-tool notices, independent of this project's code: the
# App Intents extractor says it skipped a target that does not link
# AppIntents, and xcodebuild asserts about simulator devices installed on the
# runner image (each assertion block ends with the "file a bug" line). Exact
# texts only; reported separately, every other warning stays fatal.
XCODE_APPINTENTS_SKIPPED = re.compile(
    r"^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}\.\d{3} appintentsmetadataprocessor\[\d+:\d+\] "
    r"warning: Metadata extraction skipped, no AppIntents\.framework dependency found$"
)
XCODE_SIMULATOR_ASSERTION = re.compile(
    r"^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}\.\d{3} xcodebuild\[\d+:\d+\] \[MT\] DVTAssertions: "
    r"Warning in DVTiOSFrameworks/IDEiOSSupportCore/DVTiPhoneSimulator\.m:\d+$"
)
XCODE_ASSERTION_FOOTER = (
    "Please file a bug at https://feedbackassistant.apple.com with this warning message "
    "and any useful information you can provide."
)
# dx's version check (dioxus-cli workspace.rs) logs this as an ERROR line, which
# WARNING does not match. build.py rewrites it as an Info line when only the
# CLI patch is ahead of the library (DIOXUS_CLI_VERSION vs the locked dioxus),
# so a raw one reaching CI is a real skew and fails the step like a warning.
DX_VERSION_NOTICE = "dx and dioxus versions are incompatible!"
WARNING = re.compile(r"(?i)(?:(?:^|\s)(?:warning(?:\[[^]]+\])?:|warn(?:ing)?\s+(?!0\b)\S|w:\s)|::warning(?: [^:]*)?::)")

# Only the observed Cargo/libcurl error-55 SSL and slow-transfer diagnostics may
# trigger a clean offline verification after an otherwise successful fetch.
CARGO_FETCH_TRANSIENT = re.compile(
    r"^warning: spurious network error \([1-3] tries remaining\): "
    r"(?:\[55\] Failed sending data to the peer \(OpenSSL SSL_read: "
    r"(?:SSL_ERROR_SYSCALL|OpenSSL/[0-9.]+: error:0A000126:SSL routines::unexpected eof while reading), errno 0\)"
    r"|transfer too slow: failed to transfer more than [0-9]+ bytes in [0-9]+s \(transferred [0-9]+ bytes\))$"
)

# Gradle prints the cause tree of each failure under "* What went wrong:". A
# build may be retried only when every root cause in every failure is one of
# these download answers: rate limited (429), server error (5xx) or a timeout.
# Anything else (a missing artifact, TLS trust, a compile error) is final.
GRADLE_FAILURE = re.compile(r"^FAILURE: Build (?:failed with an exception|completed with [0-9]+ failures)\.$")
GRADLE_REQUEST = re.compile(r"^Could not (?:GET|HEAD|get resource|download|head) ")
GRADLE_TRANSIENT_STATUS = re.compile(
    r"^Could not (?:GET|HEAD) 'https://[^'\s]+'\. Received status code (?:429|5[0-9]{2}) from server(?:: .*)?$")
GRADLE_TRANSIENT_TIMEOUT = re.compile(
    r"^(?:Read timed out|[Cc]onnect timed out|Connection timed out"
    r"|Connect to \S+ \[[^\]]*\] failed: (?:Read timed out|[Cc]onnect timed out|Connection timed out(?: \(Connection timed out\))?))$")
# Consequences Gradle prints beside the first cause; never a cause on their own.
GRADLE_REPEATED_CAUSE = re.compile(r"^(?:There (?:is|are) [0-9]+ more failures? with (?:an )?identical causes?\.|Skipped due to earlier error)$")
GRADLE_WRAPPER_TRANSIENT = re.compile(
    r"^Exception in thread \"main\" java\.io\.IOException: "
    r"(?:Server returned HTTP response code: (?:429|5[0-9]{2}) for URL: https://services\.gradle\.org/\S+"
    r"|Downloading from https://services\.gradle\.org/\S+ failed: timeout \([0-9]+ms\))$")
COMPILER_ERROR = re.compile(r"^(?:error(?:\[E[0-9]+\])?: |e: (?:file:|/))|could not compile `")
# Waits before each further attempt of a build that could not download. Maven
# Central has refused a hosted runner for longer than five minutes.
DEPENDENCY_RETRY_DELAYS = (60, 240, 600, 900)
MAVEN_CENTRAL_MIRROR_SCRIPT = Path(__file__).resolve().parent / "maven-central-mirror.gradle"


# The driver's functions live in frontend_parts/ and run here, in file-name
# order, in this module's own namespace: one module as before, so a test that
# patches frontend.<name> patches what every part calls.
for _part in sorted((Path(__file__).resolve().parent / "frontend_parts").glob("*.py")):
    exec(compile(_part.read_text(encoding="utf-8"), str(_part), "exec"), globals())
del _part


def main():
    configure_utf8_console()
    parser = argparse.ArgumentParser()
    parser.add_argument("action", choices=["bootstrap", "refetch", "build", "candidate", "release-version", "release-guard",
                                           "release-source", "release-reuse", "release-store-reuse",
                                           "release-android-signing", "release-macos-signing", "release-ios-signing",
                                           "release-build", "release-verify", "release-stage", "release-checksums",
                                           "release-store-check", "release-store-build", "release-store-symbols",
                                           "release-store-verify", "release-store-upload", "release-store-promote", "release-cleanup"])
    parser.add_argument("--target", choices=[p["target"] for p in PLATFORMS], default=os.environ.get("CI_FRONTEND_TARGET"))
    parser.add_argument("--profile", choices=["debug", "release"], default=os.environ.get("CI_FRONTEND_PROFILE", "release"))
    parser.add_argument("--tag", help="release-version: the pushed tag, e.g. v0.3.1b36")
    parser.add_argument("--assets", help="release-checksums: directory holding every downloaded asset")
    parser.add_argument("--release-targets", help="release-checksums: comma-separated targets that were built")
    parser.add_argument("--store", choices=sorted(STORES), help="release-store-check: the store (or promotion) to check")
    args = parser.parse_args()
    if args.action in {"bootstrap", "build", "candidate", "release-build", "release-reuse", "release-verify",
                       "release-stage", "release-store-build", "release-store-reuse", "release-store-symbols", "release-store-verify",
                       "release-store-upload", "release-store-promote"} and not args.target:
        parser.error(f"{args.action} needs --target or CI_FRONTEND_TARGET")
    if args.action in {"release-guard", "release-reuse", "release-store-reuse", "release-store-verify",
                       "release-store-upload", "release-store-promote"}:
        args.tag = args.tag or os.environ.get("RELEASE_TAG")
        if not args.tag:
            parser.error(f"{args.action} needs --tag or RELEASE_TAG")
    if args.action == "bootstrap":
        bootstrap(args.target)
    elif args.action == "refetch":
        # The dependency cache restores Cargo's registry index as it was when
        # the cache was saved, which can be older than the lock bootstrap just
        # resolved; the build then runs offline and cannot find newer crates.
        # Fetch the current lock again over the restored registry.
        fetch_application(ci_env(), "application-refetch")
    elif args.action == "build":
        run(args.target, args.profile)
    elif args.action == "candidate":
        stage_candidate(args.target)
    elif args.action == "release-source":
        release_source(os.environ.get("RELEASE_COMMIT", "").strip())
    elif args.action == "release-reuse":
        release_reuse(args.target, args.tag)
    elif args.action == "release-store-reuse":
        release_store_reuse(args.target, args.tag)
    elif args.action == "release-version":
        info = release_version(args.tag)
        github_file("GITHUB_OUTPUT", info)
        job_summary([f"## {info['name']}", f"Tag `{info['tag']}`, Android versionCode {info['version_code']}, "
                     f"Wear OS versionCode {info['wear_version_code']}."])
    elif args.action == "release-guard":
        result = release_guard(args.tag)
        github_file("GITHUB_OUTPUT", result)
        job_summary([f"Release tag `{args.tag}` is commit `{result['commit']}` on `origin/{result['release_branch']}`, "
                     "from a protected ref."])
    elif args.action == "release-store-check":
        if not args.store:
            parser.error("release-store-check needs --store")
        store_check(args.store)
    elif args.action == "release-ios-signing":
        prepare_ios_release_signing()
    elif args.action == "release-store-build":
        store_build(args.target)
    elif args.action == "release-store-symbols":
        store_symbols(args.target)
    elif args.action == "release-store-verify":
        store_verify(args.target, args.tag)
    elif args.action == "release-store-upload":
        store_upload(args.target, args.tag)
    elif args.action == "release-store-promote":
        store_promote(args.target, args.tag)
    elif args.action == "release-android-signing":
        prepare_android_release_signing()
    elif args.action == "release-macos-signing":
        prepare_macos_release_signing()
    elif args.action == "release-build":
        release_build(args.target)
    elif args.action == "release-verify":
        release_verify(args.target)
    elif args.action == "release-stage":
        release_stage(args.target)
    elif args.action == "release-checksums":
        names = [n for n in (args.release_targets or "").split(",") if n]
        if not args.assets or not names or any(n not in RELEASE_TARGETS for n in names):
            parser.error("release-checksums needs --assets and --release-targets from " + ",".join(RELEASE_TARGETS))
        print(release_checksums(args.assets, names).read_text(), end="")
    else:
        release_cleanup()

if __name__ == "__main__":
    main()
