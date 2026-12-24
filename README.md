<img src="assets/logo.svg" width="72" alt="">

# Post Timetable

Schedule, reschedule and publish posts to YouTube, Instagram, X and Facebook from your own computer or phone. There is no server and no subscription: your posts, files and sign-ins stay on your device.

![Post Timetable on Windows](docs/screenshots/windows.png)

## The apps

| App | Needs | Built with | Status |
| --- | --- | --- | --- |
| [Windows](apps/windows) | Windows 10 or 11, 64-bit | C#, .NET 10, WPF | Ready |
| [Android](apps/android) | Android 9 or newer | Kotlin, Jetpack Compose | Ready |
| [macOS](apps/macos) | macOS 14 or newer | Swift, SwiftUI | Ready |
| [Raspberry Pi](apps/raspberry-pi) | Raspberry Pi OS with desktop, 64-bit, Debian 12 or 13 | Rust, GTK 4 | Ready |
| [Linux](apps/linux) | Node.js 20 or newer | JavaScript | Ready |

Each app is separate and keeps its own posts. Its folder explains how to install, use and build it.

The apps have been tested against stand-ins for the platforms, not yet with real accounts. Try one unimportant post first.

## What it does

- Plan posts by month, week, day or hour, and drag them to a new time.
- Write one text for all platforms, or a different one for each.
- Post automatically, hand posts to the platform's own scheduler, or get a reminder to post by hand.
- Choose what happens to posts that were due while the device was off or offline.
- Use your original photos and videos, or make copies that are deleted after posting.

Automatic posting needs a one-time setup for each platform: see [Connecting accounts](shared/documentation/connecting-accounts.md).

## Folders

```
apps/      One folder for each app
shared/    Icon, font, colors, documentation and tests for all apps
docs/      Architecture and screenshots
assets/    Images for this page
.github/   Automatic builds and issue forms
```

Start with [docs/architecture.md](docs/architecture.md) to see how the apps work.

## License

Copyright © 2026 Sachin Kumar.

Post Timetable is free software. You can use, change and share it under the terms of the GNU General Public License, version 3. If you share the app or a changed version of it, you must offer its source code under the same license. It comes with no warranty. See [LICENSE](LICENSE) for the full terms.

Some parts keep their own licenses:

- The Barlow and Barlow Semi Condensed fonts are under the [SIL Open Font License 1.1](shared/assets/fonts/OFL.txt).
- The Rust libraries in the Raspberry Pi app keep the licenses listed in its package.
- The Gradle Wrapper in `apps/android` is under the Apache License 2.0.
