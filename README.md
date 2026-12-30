# appsweep

A small, preview-first app uninstaller for macOS, written in Rust.

## Usage
    cargo install --path .
    appsweep list
    appsweep scan "VLC"      # preview, changes nothing
    appsweep remove "VLC"    # asks, then moves to the Trash

## Safety choices
- Moves to the Trash, never deletes permanently
- Refuses Apple apps and running apps
- Matches on bundle ID; name-only matches are opt-in
- Skips files claimed by a sibling app (Chrome vs Chrome Canary)
- Does not follow symlinks

## Limitations
- Looks only in `~/Library`, not the system `/Library`
- Skips Group Containers, which apps can share
- Finder's "Put Back" may be unavailable; drag items out of the Trash instead
- Grant your terminal Full Disk Access if some folders cannot be read or moved
