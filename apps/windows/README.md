# Post Timetable for Windows

A native Windows app (C#, .NET 10, WPF) that schedules, reschedules and publishes posts to YouTube, Instagram, X and Facebook.

## Install it

Run `PostTimetable-Setup.exe`. It needs 64-bit Windows 10 or 11, about 175 MB, and no administrator rights. .NET comes with it.

The installer isn't signed, so Windows may say it protected your PC. Choose **More info**, then **Run anyway**. Signing needs a paid certificate.

- **Update:** run the newer installer. Your posts and sign-ins stay.
- **Remove:** Windows Settings > Apps > Post Timetable. Your posts stay in `%LOCALAPPDATA%\PostTimetable`. Delete that folder too if you don't want them.

## Good to know

- Closing the window doesn't stop the app. It stays next to the clock so posts go out. To stop it, right-click its icon there and choose Quit.
- The app posts only while it's running and the computer is awake and online. Posts already handed to YouTube's or Facebook's own scheduler go out regardless.
- Sign-ins are encrypted for your Windows user, so connect your accounts on each computer. This app doesn't share posts with the Linux app.
- If the window stays black or blank, start it with `PostTimetable.exe --software`.
- If something goes wrong, details are in `%LOCALAPPDATA%\PostTimetable\log.txt`.

## Change the code

On Windows, install the .NET 10 SDK.

- **Run it:** `dotnet run --project App`
- **Build the installer:** install [NSIS](https://nsis.sourceforge.io/Download), then run `powershell -ExecutionPolicy Bypass -File build.ps1`. The result is `dist\PostTimetable-Setup.exe`.

What's in this folder:

- `Core`: scheduling, posting, storage and sign-in. It has no Windows code.
- `App`: the window, tray icon and alerts.
- `installer.nsi`: the installer.
- `build.ps1`: puts the app together with the .NET runtime, then makes the installer.
