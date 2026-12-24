<img src="assets/logo.svg" width="72" alt="">

# Post Timetable

Schedule, reschedule and publish posts to YouTube, Instagram, X and Facebook from your own computer or phone. There is no server and no subscription: your posts, files and sign-ins stay on your device.

![Post Timetable on Windows](docs/screenshots/windows.png)

## The apps

| App | Needs | Built with | Status |
| --- | --- | --- | --- |
| [Windows](apps/windows) | Windows 10 or 11, 64-bit | C#, .NET 10, WPF | Ready |
| [Android](apps/android) | Android 9 or newer | Kotlin, Jetpack Compose | Ready |
| [macOS](apps/macos) | | Swift, SwiftUI | Planned |
| [Linux](apps/linux) | Node.js 20 or newer | JavaScript | Ready |

Each app is separate and keeps its own posts. Its folder explains how to install, use and build it.

The Windows and Android apps have been tested in emulators and against stand-ins for the platforms, not yet with real accounts. Try one unimportant post first.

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
shared/    Icon, font, colors and documentation for all apps
docs/      Architecture and screenshots
assets/    Images for this page
.github/   Automatic builds and issue forms
```

Start with [docs/architecture.md](docs/architecture.md) to see how the apps work.

## License

Copyright © 2026 Sachin Kumar. All rights reserved. See [LICENSE](LICENSE).
