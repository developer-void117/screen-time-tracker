# Bug log

Newest first.

## BUG-016: Version 0.12.0 was built but never published

- **Symptom:** The release run failed at its last step, so 0.12.0 has a tag but no download.
- **Error:** `Resource not accessible by integration` (create a release)
- **Root cause:** Most likely a commit that changed `.github/workflows` was pushed to main while
  0.12.0 was building. GitHub's built-in token may not publish a release for a commit whose
  workflow files differ from those on main. Its permissions were the same as for 0.11.0, which
  was published.
- **Fix:** 0.12.0 is skipped. 0.13.0 has everything in it.
- **Regression test:** None. It depends on when commits are pushed.
- **Lesson:** Do not push workflow changes while a release is being built.

## BUG-015: The menu of hidden icons counted as Windows Explorer

- **Symptom:** After opening the dashboard from the icons next to the clock, the "Now" box showed
  Windows Explorer instead of the app used before.
- **Root cause:** Only the desktop and the taskbar were left out by name. The menu of hidden icons
  and the Alt+Tab view belong to explorer.exe as well.
- **Fix:** For explorer.exe, only windows that show files count.
- **Regression test:** `parts_of_windows_are_not_file_windows` in `platform.rs`.
- **Lesson:** List what counts, not everything that does not.

## BUG-014: Opening the dashboard took time away from the game

- **Symptom:** While the dashboard was open over a fullscreen game, the game's time stood still.
- **Root cause:** Since BUG-012 the dashboard's own window was left out completely.
- **Fix:** That time now counts for the app used before it, as long as it still has a window.
- **Regression test:** `looking_at_the_dashboard_counts_for_the_app_used_before` in
  `tracker.rs`.
- **Lesson:** Hiding something from a list must not lose the time spent on it.

## BUG-013: Background time stood still behind the dashboard

- **Symptom:** A game open behind the dashboard got no time at all, neither as the app in use
  nor in the background.
- **Root cause:** Background time was only added when another app was in use at the moment of
  the check, and the dashboard's own window does not count as one. The check also gave a whole
  minute to whatever it saw at that moment.
- **Fix:** Every second is noted for the app in front or as idle, and each minute every running
  app gets the part of it in which it was not in front.
- **Regression test:** `a_game_behind_the_dashboard_or_behind_nobody_gets_background_time` in
  `tracker.rs`.
- **Lesson:** When one window is made an exception, check everything that asks "is an app in
  use?".

## BUG-012: The app counted itself

- **Symptom:** Screen Time Tracker was the second most used app and made "Other" the biggest
  category.
- **Root cause:** Its own window was treated like any other app.
- **Fix:** Its own window is no longer recorded, and time saved by older versions is left out of
  every list, chart, total and export.
- **Regression test:** `looking_at_the_dashboard_is_not_counted` in `tracker.rs` and
  `this_app_itself_is_never_shown` in `store.rs`.
- **Lesson:** A tool that measures should not measure itself.

## BUG-011: An older version could be offered as the newest

- **Symptom:** Version 0.5.0 was published while the build of 0.4.0 was still running. Caught
  before it did harm.
- **Root cause:** Releases built at the same time, and GitHub marks the one published last as
  the latest, which is what the update button reads.
- **Fix:** The 0.4.0 build was stopped, and releases now build one at a time.
- **Regression test:** None; the `concurrency` setting in `release.yml` takes care of it.
- **Lesson:** Jobs that publish something must run in order.

## BUG-010: The desktop shortcut kept the old icon after an update

- **Symptom:** The window showed the new icon, the desktop shortcut the old one.
- **Root cause:** Windows keeps its own copies of shortcut icons and does not notice when a
  program file with the same name gets a new icon.
- **Fix:** The installer now asks Windows to draw icons again (`src-tauri/installer.nsh`).
- **Regression test:** None; this happens inside Windows. The same request was made by hand on
  the PC where it was seen.
- **Lesson:** An icon change is only finished when the shortcuts show it too.

## BUG-009: App icons stayed letters after the app was used again

- **Symptom:** After updating to 0.3.0, Discord and Snipping Tool kept a letter instead of
  their icon, even after being used.
- **Root cause:** The dashboard remembered "no icon" for as long as the window was open. The
  app only learns where such programs are installed on their next use.
- **Fix:** Only icons that were found are remembered, and an app that gains time is asked again.
- **Regression test:** None automated. Checked in the running app: a program's location was
  added while the window was open, and its icon appeared at the next refresh.
- **Lesson:** Do not remember "not found" when the answer can change.

## BUG-008: Some apps had clumsy names or a share of 0%

- **Symptom:** Snipping Tool was listed as "SnippingTool.exe", and a category with a few
  seconds of use showed "0%".
- **Root cause:** Some programs describe themselves with just their file name, and small shares
  were rounded down to nothing.
- **Fix:** A description that is only a file name is not used as is, and shares below 1% say
  "under 1%". Saved names are corrected the next time the app is used.
- **Regression test:** `readable_names_and_valid_categories` in `categories.rs` and
  `rounds, but does not hide small parts` in `format.test.ts`.
- **Lesson:** Data from other programs needs checking before it is shown.

## BUG-007: Big numbers wrapped and app names were cut off

- **Symptom:** With the new side menu, "8 h 52 min" broke over two lines and the most used app
  showed as "Visual Studio C...".
- **Root cause:** The menu made the cards narrower, but the text kept its old size.
- **Fix:** Smaller text, numbers never wrap, and app names may use two lines.
- **Regression test:** None automated; checked in screenshots at 1000 px and 640 px wide.
- **Lesson:** After a layout change, look again at everything inside it.

## BUG-006: The app did not build after adding updates

- **Symptom:** The Rust build stopped.
- **Error:** `error[E0433]: cannot find \`serde_json\` in the list of imported crates` at
  `tauri::generate_context!()`.
- **Root cause:** Tauri turns plugin settings from `tauri.conf.json` into code that uses
  `serde_json`. No plugin had settings there before the updater.
- **Fix:** Added `serde_json` as a dependency.
- **Regression test:** The build itself.
- **Lesson:** Code made by a macro can need dependencies that our own code never names.

## BUG-005: The app used 163 MB of memory with its window closed

- **Symptom:** Seven web engine processes kept running while the app only sat in the tray.
- **Root cause:** The window was created hidden at startup, and closing it only hid it again.
- **Fix:** The window is created when opened and really closed when closed. The app itself
  keeps running until Quit. Memory in the tray went from 163 MB to about 3 MB.
- **Regression test:** None automated. Checked by opening, closing and reopening the window
  while counting web engine processes: 0, 1, 0, 1, 0.
- **Lesson:** A hidden window costs as much as a visible one. Measure all child processes.

## BUG-004: The dashboard said "1 min more than the week before (0%)"

- **Symptom:** A tiny difference was shown as an increase of 0%.
- **Root cause:** Only the difference in minutes was checked for being too small, not the
  rounded percentage.
- **Fix:** Below 1 minute or 0% after rounding it says "About the same as the week before".
- **Regression test:** `says how much more or less` in `src/week.test.ts`.
- **Lesson:** Check the numbers as they are shown, after rounding.

## BUG-003: The sample data showed hours longer than an hour

- **Symptom:** In the browser preview, some bars in the hourly chart went up to 1 h 10 min.
- **Root cause:** `src/demo.ts` picked each app's time on its own and never checked the sum.
  Real data cannot do this, because only one app counts at a time.
- **Fix:** Each sample hour is scaled down to fit.
- **Regression test:** None. The file is only used in development; checked in the screenshots.
- **Lesson:** Sample data must follow the same rules as real data, or it shows false problems
  and hides real ones.

## BUG-002: Chart text was cut off or crossed by lines

- **Symptom:** The axis label "1 h 30 min" lost its first characters, and gridlines ran
  through the totals above the bars in the Week chart.
- **Root cause:** The space left of the chart was sized for short labels such as "30 min", and
  the totals had no background.
- **Fix:** More space on the left, and an outline in the background colour around the totals.
- **Regression test:** None; checked in screenshots at 1000 px and 640 px wide, light and dark.
- **Lesson:** Size the axis for the longest label it can show, and look at the rendered chart.

## BUG-001: Clippy rejected the tracking loop

- **Symptom:** `cargo clippy -- -D warnings` failed.
- **Error:** `error: for loop on unbounded range` at `src/lib.rs`, and a `collapsible_if` in
  `src/sessionizer.rs`.
- **Root cause:** The loop counted ticks with `for tick in 0u64..` and checked the limits every
  60th tick. Newer Clippy versions reject ranges without an end. Counting ticks also made
  "every minute" longer whenever a tick was slow.
- **Fix:** A plain `loop` that measures the time since the last check, and one combined `if`.
- **Regression test:** Clippy runs with warnings as errors in CI.
- **Lesson:** Measure time with a clock, not by counting loops.
