# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.5.2](https://github.com/sincekmori/copycopy/compare/v0.5.1...v0.5.2) - 2026-12-31

### Other

- *(deps)* bump the cargo group with 16 updates
- allow clippy::redundant_closure where macOS adds up the monitors, since the replacement that clippy 1.101 asks for does not compile on the minimum supported Rust 1.89, so that the CI on main passes again

## [0.5.1](https://github.com/sincekmori/copycopy/compare/v0.5.0...v0.5.1) - 2026-12-24

### Other

- *(deps)* bump the cargo group across 1 directory with 15 updates
- have Dependabot's updater run the current stable cargo through rust-toolchain.toml, so that the minimum publish age of one day also holds for the versions it writes to Cargo.lock

## [0.5.0](https://github.com/sincekmori/copycopy/compare/v0.4.5...v0.5.0) - 2026-12-20

### Added

- [**breaking**] every capture says where the foreground window was and how far all monitors reach, as CaptureEvent::window_placement in the coordinates the OS lays its monitors out in, so that a host finds the window's monitor whatever unit its GUI toolkit counts in, and the GNOME Shell extension loads on GNOME 51 and keeps each capture's own window when two overlap

### Fixed

- when GNOME Shell does not run the extension the trigger status says why instead of always asking for another login, and an application started along with the shell waits for the extension instead of reporting it missing

### Other

- *(deps)* move the GNOME backend from zbus 5 to zbus 6, which takes 37 crates out of the Linux build, needs Rust 1.89, and makes the listener report a session bus that went away

## [0.4.5](https://github.com/sincekmori/copycopy/compare/v0.4.4...v0.4.5) - 2026-11-17

### Fixed

- a listener thread that a panic ends reports TriggerStatus::Failed with the panic's message instead of leaving the trigger dead in silence
- one clipboard context serves every read instead of a new one per read, which on X11 left two connections to the server and a thread behind with every capture
- a panic while reading on the macOS main thread ends that one capture instead of aborting the host process, by being caught before it unwinds into libdispatch and carried on in the capture's worker thread
- a capture that panics no longer silences the trigger for good, now that the in-flight gate is given back when the capture's worker thread unwinds and the GNOME Wayland listener outlives a handler that panics

### Other

- a PNG the clipboard holds is delivered as it is, with its size read from the header, instead of being decoded and encoded again
- *(deps)* bump the cargo group across 1 directory with 59 updates
- say that on GNOME Wayland a double-copy made while the handler is still running waits its turn instead of being dropped
- keep dotfiles and the contributor guide out of the published crate, so that editing them is not a package change
- the GNOME listener hands each reply to the handler in a function of its own, listeners report a failure through one helper, and one function runs gsettings
- the double-tap state carries the time of its first press instead of keeping it in a second field
- the trigger cooldown lives in the capture gate, both key listeners fire a capture through one function, the macOS main-thread hop goes through dispatch2's run_on_main, and the foreground snapshot is built in one place
- hold cargo's resolver to versions that have been public for one day, with the minimum publish age Cargo 1.100 introduces, and keep that config file out of the published crate
- tell contributors that pull requests are checked with cargo-deny's bans, licenses and sources, and that advisories are checked on main on a schedule

## [0.4.4](https://github.com/sincekmori/copycopy/compare/v0.4.3...v0.4.4) - 2026-10-23

### Other

- exclude deny.toml and release-plz.toml from the published crate so tool-config edits no longer trigger releases
- ignore the zbus 5 unmaintained advisories RUSTSEC-2026-0370, 0371 and 0372 until x-win moves to zbus 6

## [0.4.3](https://github.com/sincekmori/copycopy/compare/v0.4.2...v0.4.3) - 2026-10-02

### Fixed

- a clipboard its owner has just emptied is waited for instead of being read as empty — measured in Excel on Windows, the second Ctrl+C empties the clipboard, which is the change a capture wakes up on, and puts the cells back some fifty milliseconds later; a capture now goes back to a clipboard that holds nothing at all, without opening it, for up to two seconds

## [0.4.2](https://github.com/sincekmori/copycopy/compare/v0.4.1...v0.4.2) - 2026-10-02

### Fixed

- a clipboard that offers what it will not hand over yet is read again instead of being taken for empty — on Windows and Linux a capture goes back to it for up to two seconds when another program has it open or a format it offers fails to read, which is the state a spreadsheet's cells leave it in right after the copy

## [0.4.1](https://github.com/sincekmori/copycopy/compare/v0.4.0...v0.4.1) - 2026-10-02

### Fixed

- the URL is None on Linux, where x-win answers the lookup with a sentence saying it cannot read one and that sentence was passed on as the browser's address

## [0.4.0](https://github.com/sincekmori/copycopy/compare/v0.3.6...v0.4.0) - 2026-10-01

### Added

- skip copies their source marked as a secret and deliver the text when an app puts a picture of it on the clipboard too

### Fixed

- keep a % in a file name when the clipboard hands back a path, percent-decoding only file:// URLs

### Other

- update the README dependency snippet from 0.3 to 0.4

## [0.3.6](https://github.com/sincekmori/copycopy/compare/v0.3.5...v0.3.6) - 2026-09-04

### Other

- exclude .github from the published crate so CI-config changes no longer trigger releases
- add a 7-day dependabot cooldown so dependency bumps are only proposed after a version has been public for a week

## [0.3.5](https://github.com/sincekmori/copycopy/compare/v0.3.4...v0.3.5) - 2026-09-04

### Other

- *(deps)* bump crate-ci/typos in the actions group
- *(deps)* bump x-win from 5.7.1 to 5.8.0 in the cargo group

## [0.3.4](https://github.com/sincekmori/copycopy/compare/v0.3.3...v0.3.4) - 2026-07-22

### Fixed

- stop asking for Accessibility in the CGEventTap error since a ListenOnly tap needs Input Monitoring only

### Other

- describe the trigger as a double-copy (press Ctrl/Cmd+C twice) so natural-language searches match

## [0.3.3](https://github.com/sincekmori/copycopy/compare/v0.3.2...v0.3.3) - 2026-07-17

### Other

- sharpen the crates.io keywords and categories for discoverability

## [0.3.2](https://github.com/sincekmori/copycopy/compare/v0.3.1...v0.3.2) - 2026-07-17

### Other

- migrate the macOS backend to the objc2 crate family and dispatch2
- apply the Rust 2024 style edition import ordering
- commit Cargo.lock following the current Cargo guidance for libraries
- move the missing_docs lint to the Cargo.toml lints table
- add a related-crates comparison section to the README
- migrate to the Rust 2024 edition and declare the verified MSRV of 1.88

## [0.3.1](https://github.com/sincekmori/copycopy/compare/v0.3.0...v0.3.1) - 2026-07-16

### Fixed

- remove stale disabled-extensions entries and enable the extension via the running shell when possible

## [0.3.0](https://github.com/sincekmori/copycopy/compare/v0.2.1...v0.3.0) - 2026-07-16

### Added

- report trigger status to the host via start_with_status

### Other

- update the README dependency snippet from 0.2 to 0.3

## [0.2.1](https://github.com/sincekmori/copycopy/compare/v0.2.0...v0.2.1) - 2026-07-16

### Other

- update the README dependency snippet from 0.1 to 0.2

## [0.2.0](https://github.com/sincekmori/copycopy/compare/v0.1.3...v0.2.0) - 2026-07-16

### Added

- add GNOME Wayland backend via embedded Shell extension

### Other

- remove stale Linux-unsupported wording from CONTRIBUTING and the example, add a GNOME extension development guide, and add the linux crate keyword
- make release-plz bump the minor version for feat commits during 0.x so feature releases are an explicit opt-in for consumers
- ignore quick-xml build-dep advisories RUSTSEC-2026-0194/0195 in cargo-deny (xcb parses only its own bundled XML at build time and pins quick-xml 0.30)
- run clippy and tests on ubuntu-latest
- document GNOME Wayland support in README

## [0.1.3](https://github.com/sincekmori/copycopy/compare/v0.1.2...v0.1.3) - 2026-07-02

### Other

- *(deps)* bump crate-ci/typos in the actions group

## [0.1.2](https://github.com/sincekmori/copycopy/compare/v0.1.1...v0.1.2) - 2026-06-25

### Other

- single-source crate docs, dynamic license badge, and a DRY polling helper

## [0.1.1](https://github.com/sincekmori/copycopy/compare/v0.1.0...v0.1.1) - 2026-06-24

### Fixed

- *(macos)* support core-graphics 0.25
