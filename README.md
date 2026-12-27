# Hourtide

A screen time tracker for Windows: it records how long you use each app and game. It sits next
to the clock, and everything it records stays on your PC. Up to version 0.12.0 it was called
Screen Time Tracker.

- **Dashboard**: screen time for each date of the week, your daily average compared with the
  week before, and your most used app
- **Real app icons** next to every name, and a banner in the colours of your most used app
- **Today**: the day hour by hour, compared with yesterday, with your longest stretch without a
  break. Point at a bar to see the apps behind it
- **Idle time**: every minute with the screen on is in your total. When you are away or not
  using an app, it is shown apart as idle
- **Your day**: a strip that shows which app you used when
- **A page for each app**: time per day, longest session and when you usually use it. Click
  any app to open it
- **Apps**: search, sort, hide the ones you do not care about, put each app in a category and set daily limits, for an app or a whole category
- **Limits**: see how much is left, and get one reminder when you reach one. Nothing is ever
  blocked
- **Focus timer**: set 25, 50 or any number of minutes aside for a category or an app. You get a
  notification at the end and see how much of the time really went there
- **Break reminder** after 2 hours without a break; choose another time or turn it off
- **Weekly summary** in one notification when a new week starts
- **Background time**: how long apps were open behind the one you used, kept apart from your
  screen time
- **Light and dark** look, or the same as Windows
- **Updates** when you ask for them, with one button
- **Pause, export to a spreadsheet, or clear your history** whenever you like

![Dashboard: daily average, most used app and screen time by date](docs/screenshots/dashboard-dark.png)

<details>
<summary>More screenshots</summary>

![Dashboard, light](docs/screenshots/dashboard-light.png)
![Today](docs/screenshots/today-light.png)
![Focus timer](docs/screenshots/focus-dark.png)
![Apps](docs/screenshots/apps-light.png)
![Settings](docs/screenshots/settings-dark.png)

</details>

The screenshots show made-up sample data.

## Install

1. Download the setup file from [Releases](https://github.com/developer-void117/screen-time-tracker/releases).
2. Run it. It installs for your user only and needs no admin rights.
3. Windows may show a blue **"Windows protected your PC"** screen. That is because the app is
   not signed with a paid certificate. Choose **More info**, then **Run anyway**.

Closing the window keeps the app running next to the clock. Right-click its icon to pause or
quit. To start it with Windows, turn that on in Settings.

To update, press **Check for updates** in Settings. Version 0.1.0 does not have that button
yet, so install the newer version over it once; your history is kept.

## Games and anti-cheat

The app is designed to stay well clear of anything a cheat does. Once a second it asks
Windows which window is in front, which program owns it, and how long ago you last used the
keyboard, mouse or controller. These are the ordinary, read-only questions that Task Manager
and similar tools ask. App icons are read from the program files on disk, like File Explorer
does, and only while the dashboard is open.

| It never does this | What it means |
| --- | --- |
| Code injection | Puts nothing inside a game or any other program |
| Hooks | Does not listen in on input or drawing |
| Overlays | Draws nothing over games |
| Memory reading | Asks only for the program's file name, the most limited access Windows offers |
| Drivers or admin rights | Runs as a normal program |
| Key logging | Knows *when* you last pressed something, never *what* |
| Screenshots or window titles | Never looks at what is on screen |

No anti-cheat maker publishes a list of approved programs, so nobody can promise how one will
behave. All the code that talks to Windows is in one file you can check:
[platform.rs](src-tauri/src/platform.rs).

## Privacy

The app saves app names, file locations, start and end times, your focus sessions and settings. They go in
one file, `%APPDATA%\dev.screentime.tracker\tracker.sqlite3`. History older than 2 months is
deleted automatically, so export it first if you want to keep it. There is no account.

The app goes online only when you press **Check for updates** in Settings. It then asks GitHub
for the newest version and sends nothing about you or your usage. The setup program may download Microsoft's WebView2,
which shows the window, if your PC does not have it.

## How it decides what counts

- **The app in front counts.** Apps in the background do not, even if they play music.
- **Background time is kept apart.** Once a minute the app looks at the public list of running
  programs. Every app you have used before that is running gets the screen time in which it was
  not in front, also while you are idle. It is shown next to each app but
  not added to the total, because several apps run at once. No running program is opened for this.
- **This app itself is never listed.** Time you look at it counts for the app you used
  before it, or as idle if that is closed.
- **Idle:** after 5 minutes without input (you can change this) the time counts as idle, from
  your last input on. The empty desktop and the lock screen are idle too.
- **Fullscreen games and videos always count**, because people watch without touching anything.
- **Videos in a window count too.** After 20 seconds without input the app asks Windows two
  things: is a program keeping the screen on, as players do during a video, and is the app in
  front making sound, as the volume mixer shows. It never learns what is playing. Music alone
  does not count, and neither does a video without sound.
- **Controllers count as input.** A stick that drifts on its own does not.
- **The daily average** covers days with recorded time. Today is left out until it is over.
- **Screen off, sleep and pausing** do not count. Windows tells the app when it turns the screen
  off; it cannot see that you pressed the button on the monitor itself.
- **Games** are recognised by the folder their launcher installs into (Steam, Epic, Riot, Xbox
  and others) or by name. If a guess is wrong, change it on the Apps page.

## Resource use

Measured on a 16-core Windows 11 PC with a development build, running next to a game:

| | Processor | Memory |
| --- | --- | --- |
| Tracking, dashboard closed | about 0.1% of one core | about 3 to 8 MB |
| Dashboard open | only while you look at it | about 160 MB, given back when you close it |

The dashboard is a web page, and the web engine that draws it needs most of that memory. So
it only exists while the window is open. A program is looked up when the window in front
changes, not every second.

## Limitations

- Windows only.
- A fullscreen game left running while you are away still counts.
- One app counts at a time, also with several monitors. A video on the other monitor does not
  count while a different app is in front.
- A video left playing while you are away still counts.
- All websites count as your browser, because the app does not look at pages or titles.
- Limits are checked once a minute, and Windows may hold back notifications during a game.
- Background time can be up to a minute off when a program starts or closes, and one that keeps running after you close
  its window still counts as open.
- Pausing lasts until you resume or restart the app.
- Store games installed in a protected folder may start out as "Other".

## How it is built

[Tauri 2](https://tauri.app) with Rust for tracking and React for the dashboard.

```mermaid
flowchart LR
    W[Windows] -->|app in front, idle time| P[platform.rs]
    P -->|once a second| E[tracker.rs<br/>engine]
    E <--> S[sessionizer.rs<br/>when time starts and stops]
    E --> D[(store.rs<br/>SQLite file)]
    E -->|limit reached| N[Notification]
    D --> C[commands.rs]
    C --> U[Dashboard<br/>React]
    T[Tray icon] -->|open, pause, quit| E
```

The rules in `sessionizer.rs` and `tracker.rs` never read the clock or call Windows
themselves, so the tests run them with made-up times.

## Development

You need [Node](https://nodejs.org) 22 or newer, [Rust](https://rustup.rs), and the Visual
Studio C++ build tools.

```sh
npm install
npm run tauri dev      # run the app
npm run dev            # only the dashboard with sample data, at http://localhost:1420
npm run tauri build    # make the installer

npx tsc && npm test    # check the dashboard
cd src-tauri
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

To release, raise the version in `package.json`, `src-tauri/Cargo.toml` and
`src-tauri/tauri.conf.json`, then push a tag such as `v0.2.0`. GitHub builds, signs and
publishes the installer. Installed copies only accept updates signed with the private key
stored in the `TAURI_SIGNING_PRIVATE_KEY` repository secret.
Bugs found so far, with their causes and fixes, are in [docs/BUGLOG.md](docs/BUGLOG.md).
