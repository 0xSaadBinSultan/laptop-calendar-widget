# Native Rust desktop interfaces

Linux GTK3 interfaces for Calendar, GitHub, Codeforces and LeetCode widgets. Each window has a small resident Rust process. Existing Python provider adapters run as short-lived workers only while refreshing; account tokens, private feeds, profiles, caches and geometry stay in their existing user directories.

## Features

Calendar preserves Sunday-first month navigation, Today, event-day markers, selected-day agenda, dated and undated Google Tasks, completed task styling, timezone/DST handling, exclusive all-day end dates, cached offline display and configurable refresh. Activity preserves yearly heatmaps, month/weekday labels, cell tooltips, contribution/submission totals and separate LeetCode problem totals/difficulty details.

All windows are frameless desktop panels with drag handles, eight resize handles, Shift corner resizing, saved size/position, Set position/Reset position, off-screen recovery and the shared background-opacity preference. Menu actions include refresh, opening the source site, positioning and quitting. Existing launchers and login preferences continue to work.

The timer, music player and other widgets retain their current implementations. This is a resident-interface migration, not a removal of every Python dependency.

## Build and install

Requires Linux, Rust 1.85 or newer, GTK3 >=3.22, GDK-Pixbuf, GLib and Cairo runtime libraries. On Debian/Ubuntu: `sudo apt install cargo rustc libgtk-3-0 python3`. Calendar workers additionally need the original Calendar virtual environment and its Google/ICS dependencies. Activity adapters use the Python standard library.

```sh
cargo build --release --locked
cargo test --locked
python3 tests/integration.py target/release/laptop-native-widgets
python3 install_native.py --mode calendar
```

Choose `--mode activity` for the activity repository. `--mode both` installs all four when both existing backend directories are present. Integration tests need `xvfb` and operate on temporary synthetic files. No test reads account credentials or private history.

The installer expects provider adapters at `~/.local/share/laptop-calendar/backend.py` and/or `~/.local/share/laptop-activity/backend.py`. It changes only the chosen interfaces using systemd user overrides, saves a private rollback manifest under `~/.local/state/laptop-native-widgets/`, and preserves which services were running. It does not enable login startup or start closed widgets. Its printed rollback command restores the previous interfaces.

The original Python adapters and configuration remain supported. Calendar's existing cross-platform Qt app is unaffected; this additional Rust interface targets Linux/X11. Desktop placement below application windows depends on the window manager; Wayland support has not been validated.

## Run directly

```sh
target/release/laptop-native-widgets calendar
target/release/laptop-native-widgets github
target/release/laptop-native-widgets codeforces
target/release/laptop-native-widgets leetcode
```

`--offline` reads only cached data. `--backend-root PATH` selects the directory containing backend.py and rust_sync_worker.py. Normal installs use the existing private config/cache paths and single-instance locks. Online refresh runs outside GTK's event loop, is bounded to 150 seconds, and keeps the last cache after failure. Workers inherit the current user's local authorization; this project contains no account credentials.

`--data-root PATH --offline --self-test --preview preview.png` runs a synthetic integration check with isolated config/cache/position paths. Preview/testing requires an isolated data root and offline mode. `--quit-after SECONDS` is useful for supervised startup checks.

## Memory measurement

Two isolated Xvfb rounds used the complete installed Python GTK implementations and this complete Rust interface, all four modes together, identical synthetic caches, matching geometry, and a three-second warmup. Automatic network fetching was disabled for both to compare idle resident state. PSS totals were 175–185 MiB for Python versus about 104 MiB for Rust, saving 72–81 MiB in this setup. These figures are not live-desktop measurements and do not include transient Python sync workers. GTK/font/rendering behavior and shared-library accounting affect results.

## Implementation

The small ffi.rs module declares only the GTK3/GLib/Cairo APIs used here. GTK objects and all callbacks stay on the main thread; worker threads exchange completion messages only. Cache writes remain the responsibility of the existing atomic-write adapters. Rust geometry writes use private 0600 atomic replacements. The ABI links runtime library sonames directly, so GTK development headers are not needed to build on Linux.

Application code is MIT. Rust dependencies retain their upstream licenses: serde_json (MIT/Apache-2.0), chrono (MIT/Apache-2.0), chrono-tz (MIT/Apache-2.0), libc (MIT/Apache-2.0), and their transitive dependencies as recorded in Cargo.lock. GTK/GLib/Cairo are dynamically linked system libraries under their respective upstream licenses.
