# Post Timetable for macOS

A native Mac app (Swift, SwiftUI) that schedules, reschedules and publishes posts to YouTube, Instagram, X and Facebook.

![Post Timetable on a Mac](../../docs/screenshots/macos.png)

## Install it

Open `PostTimetable.dmg` and drag **Post Timetable** to Applications. It needs macOS 14 or newer and runs on Apple silicon and Intel Macs.

The app isn't signed with a paid Apple Developer certificate, so macOS blocks it the first time:

1. Open the app once and close the message.
2. Go to System Settings > Privacy & Security, scroll down, and choose **Open Anyway** next to Post Timetable.

Then turn on **Start Post Timetable when I sign in to this Mac** in the app's Settings, and allow notifications when macOS asks.

- **Update:** quit the app, then drag the new version over the old one. Your posts and sign-ins stay. macOS may ask once whether the app may use its key in your Keychain: choose Always Allow.
- **Remove:** drag the app to the Trash. Your posts stay in `~/Library/Application Support/PostTimetable`. Delete that folder too if you don't want them.

## Good to know

- Closing the window doesn't stop the app. It stays in the menu bar so posts go out. To stop it, choose Quit there.
- The app posts only while it's running and the Mac is awake and online. A sleeping Mac can't post. Posts already handed to YouTube's or Facebook's own scheduler go out regardless.
- If you move or rename a photo or video on the same disk, the app still finds it. A file in the Trash or on another disk counts as missing, and the app tells you.
- Sign-ins are encrypted with a key in your Keychain, so connect your accounts on each computer. This app doesn't share posts with the other apps.

## Change the code

You need Xcode 16 or newer. There is no Xcode project: open this folder in Xcode as a Swift package, or use Terminal.

- **Build the app and disk image:** `./build.sh`. The result is in `out`.
- **Sign it with your own certificate:** `SIGN="Developer ID Application: Your Name (TEAMID)" ./build.sh`. To let others open it without a warning, also have Apple notarize it.
- **Test the engine:** `swift build && ../../shared/tests/run.sh "$PWD/.build/debug/TestHost"`. This needs Node.js.
- **Test the app:** `TESTING=1 ./build.sh && tests/walk.sh`. It opens the app, uses the mouse and keyboard, and posts to stand-in platforms. It needs a permission to control the Mac (Accessibility).

What's in this folder:

- `Sources/Core`: scheduling, posting, storage and sign-in. It has no code for the screen.
- `Sources/App`: the window, menu bar icon and alerts.
- `Sources/TestHost`: puts the engine behind the same web interface as the Linux app, for tests.
- `Resources`: the icon, colors and app information.
- `tests`: walks through the real app.
