# Post Timetable for Raspberry Pi

A native app for the Raspberry Pi desktop (Rust, GTK 4) that schedules, reschedules and publishes posts to YouTube, Instagram, X and Facebook. It doesn't need a browser or Node.js to run.

![Post Timetable on a Raspberry Pi](../../docs/screenshots/raspberry-pi.png)

## Install it

It needs the 64-bit Raspberry Pi OS with desktop, based on Debian 12 (Bookworm) or 13 (Trixie). To check, run `dpkg --print-architecture` in the terminal. It should say `arm64`.

Download `PostTimetable-RaspberryPi-arm64.deb`, open the terminal, and run:

```
sudo apt install ~/Downloads/PostTimetable-RaspberryPi-arm64.deb
```

Then open **Post Timetable** from the menu, under Internet. In Settings, turn on **Start Post Timetable together with the Pi**.

- **Update:** quit the app in its Settings, then install the new version the same way. Your posts and sign-ins stay.
- **Remove:** run `sudo apt remove post-timetable`. Your posts stay in `~/.local/share/post-timetable-pi`. Delete that folder too if you don't want them.

## Good to know

- Closing the window doesn't stop the app. It keeps running so posts go out. To stop it, choose Quit in Settings.
- The app posts only while the Pi is on and online. It starts once the desktop has loaded, so keep Desktop Autologin on if the Pi runs without you.
- A Pi doesn't know the time after it was unplugged. The app waits until the Pi has the right time from the internet before it sends anything.
- Sign-ins are in a file that only your user can read, but they aren't encrypted. Someone who takes the SD card can read them.
- If you move or rename a photo or video inside your home folder, the app still finds it. If you add files from a USB stick, choose **Make a copy in the app** in Settings.
- This app doesn't share posts with the other apps, so connect your accounts here too.

## Change the code

You need Rust 1.88 or newer, and these packages:

```
sudo apt install build-essential libgtk-4-dev dpkg-dev librsvg2-bin python3
```

- **Run it:** `cargo run`
- **Build the package:** `./build.sh`. The result is in `out`. Build on Debian 12 if it should also run there.
- **Test the engine:** `cargo build -p testhost && ../../shared/tests/run.sh "$PWD/target/debug/testhost"`. This needs Node.js.
- **Test the app:** `cargo build --features testing && tests/walk.sh`. It opens the app on a screen of its own, uses the mouse and keyboard, and posts to stand-in platforms. The script lists what it needs.

What's in this folder:

- `core`: scheduling, posting, storage and sign-in. It has no code for the screen.
- `app`: the window, alerts and running in the background.
- `testhost`: puts the engine behind the same web interface as the Linux app, for tests.
- `package`: what goes into the installer besides the app.
- `tests`: walks through the real app.
