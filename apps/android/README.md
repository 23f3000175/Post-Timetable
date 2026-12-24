# Post Timetable for Android

A native Android app (Kotlin, Jetpack Compose) that schedules, reschedules and publishes posts to YouTube, Instagram, X and Facebook. It needs Android 9 or newer.

## Install it

1. Send `PostTimetable.apk` to your phone and open it there.
2. Android asks whether that app (your browser or file manager) may install apps. Allow it.
3. If Play Protect says it doesn't know the app, choose **More details**, then **Install anyway**. That happens with any app from outside the Play Store.
4. Open the app and turn on notifications when it asks.

To update, install the newer APK over the old one. Your posts stay.

## Posting on time

You can close the app. Android wakes it when a post is due. Three things can still get in the way:

- **Battery saving.** Settings in the app shows whether it's on. If posts go out late, set Battery to Unrestricted for this app. On Xiaomi, Oppo, Vivo, Realme and OnePlus phones, also turn on Autostart.
- **Force stop.** After you force-stop the app in Android's settings, it does nothing until you open it again.
- **No internet.** The post waits, and goes out or asks you first, as you chose in Settings.

## Good to know

- Without a connected account, the app reminds you and opens the platform's own app with your text and files.
- Sign-ins are encrypted with a key in the phone's secure storage and are left out of backups, so connect your accounts again on a new phone. This app doesn't share posts with the computer versions.
- For YouTube, make a Google client of the type **Desktop app**, also for this phone app.
- Hold a post to drag it to another day or hour.

## Change the code

Open the folder in Android Studio, or run `./gradlew :app:assembleRelease` with JDK 21 and the Android SDK 36.

- `core`: scheduling, posting, storage and sign-in. It has no Android code.
- `app`: the screens, alarms, notifications and file access.

## Sign a release

The signing key is not in this repository, and must never be added to it. Put your own copies of `signing.jks` and `signing.properties` in this folder before you build a release. Git ignores both files. Without them the build still works, but the APK is unsigned and can't be installed.

Keep the key private and safe. Android only accepts an update signed with the same key. Anyone who has it can make an update that your phone trusts, and without it you'd have to remove the app and lose its posts to install a new version.
