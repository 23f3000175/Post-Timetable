# Architecture

Post Timetable is a set of separate native apps that behave the same way. There is no server: each app keeps its own posts, files and sign-ins on its own device, and talks to the platforms directly.

| App | Language and toolkit | Status |
| --- | --- | --- |
| `apps/windows` | C#, .NET 10, WPF | Ready |
| `apps/android` | Kotlin, Jetpack Compose | Ready |
| `apps/macos` | Swift, SwiftUI | Ready |
| `apps/raspberry-pi` | Rust, GTK 4 | Ready |
| `apps/linux` | JavaScript, Node.js, opens in the browser | Ready |

## The parts of an app

Each app has the same two layers:

- **The engine** decides what to send and when, talks to the platforms, and stores everything. It has no code for the screen or the operating system. (`Core` on Windows and macOS, `core` on Android and Raspberry Pi, `server.js` and `lib` on Linux.)
- **The app around it** has the screens, alerts, file pickers and whatever keeps it running. (`App`, `app`, and `public`.)

The engine is written again in each language, so its files match: `Engine.cs`, `Engine.kt`, `Engine.swift` and `engine.rs` do the same job as `scheduler.js`. A change in behavior belongs in all of them. The [behavior tests](../shared/tests) check that an engine still does what it should.

## The life of a post

A post has a time, text, files and one entry for each platform. Each entry has its own status:

| Status | Meaning |
| --- | --- |
| `waiting` | Not sent yet |
| `sending` | Going out now |
| `handed` | The platform's own scheduler has it |
| `toset` | The user has to put it in the platform's scheduler |
| `remind` | It's time for the user to post it by hand |
| `missed` | The device was off or offline, and Settings says to ask first |
| `failed` | It didn't go out, with the reason |
| `posted` | It's out |

Who publishes an entry depends on Settings, the post itself and whether the account is connected: the app, the platform's scheduler (filled in by the app, or by the user), or the user after a reminder.

## Rules that must not break

- **Nothing is posted twice.** If the connection drops during the request that publishes, the app can't know whether it worked. It marks the post as failed and tells the user to look first. It never tries that request again by itself.
- **No internet isn't a failure.** The post is held and goes out, or asks, once the connection is back.
- **Originals are never deleted.** Only copies that the app made can be, and only after their post is out everywhere.
- **Sign-ins stay private.** Windows encrypts them for the user (DPAPI), Android with a key in the Keystore, and macOS with a key in the Keychain. On Linux and Raspberry Pi they are in a file that only the user can read, but not encrypted: a Pi often runs without anyone there to unlock a keyring.

## Staying awake

- **Windows:** the app stays next to the clock after its window is closed, and can start with Windows.
- **Android:** an exact alarm wakes the app when a post is due, and a foreground service keeps it awake while it uploads. When the internet is missing, a job wakes it once the connection is back.
- **macOS:** the app stays in the menu bar after its window is closed, and can start with the Mac. It keeps the Mac awake only while it is sending. A sleeping Mac posts after it wakes up.
- **Raspberry Pi:** the app keeps running after its window is closed, and can start with the desktop. A Pi has no clock that runs while it's unplugged, so after a restart the app sends nothing until the Pi has the right time from the internet.
- **Linux:** a systemd user service runs it in the background.

## Where the data is

| App | Folder |
| --- | --- |
| Windows | `%LOCALAPPDATA%\PostTimetable` |
| macOS | `~/Library/Application Support/PostTimetable` |
| Android | The app's private storage, left out of backups |
| Raspberry Pi | `~/.local/share/post-timetable-pi` |
| Linux | `~/.local/share/post-timetable` |

Posts are in `timetable.json`, which is replaced in one step so that a crash can't damage it. Copied files are in `media`.
