# Post Timetable

Schedule, reschedule and publish posts to YouTube, Instagram, X and Facebook from your own computer.

## Start it

Open a terminal in this folder.

- **Try it:** `./start.sh` (keep the terminal open while you use it)
- **Keep it:** `./install.sh` runs it in the background every time you log in, and adds it to your apps menu. Close `start.sh` first.
- **Take it off again:** `./install.sh --remove`

It opens at http://127.0.0.1:4680. Only this computer can reach it. If you don't have Node.js 20 or newer, the first run downloads a private copy.

## Update it

Stop the app (Ctrl+C in its terminal), replace this folder with the new one, and start it again. If you use the background version, run `./install.sh` again instead. Your posts and sign-ins are kept.

## Reminders or automatic posting

It works right away with **reminders**: at the set time it shows you the post with its text and files, and you post it by hand.

For **automatic posting**, open Accounts in the app and follow the steps for each platform:

| Platform | What you need |
| --- | --- |
| Facebook | A Page (not a personal profile) and a free Meta developer app |
| Instagram | A creator or business account linked to that Page |
| X | A developer app with paid credits: about $0.015 a post, or $0.20 with a link |
| YouTube | A Google Cloud project. Google keeps its uploads private until the project passes a free audit |

## Keep track by hour and by day

Day shows one day hour by hour, with the number of posts in each hour and each day of that week. Click a date in Month or Week to open its day, or click an empty hour to add a post there.

## Change the colors

Pick Blossom, Lagoon or Night in Settings.

## Who publishes: the app or the platform's scheduler

In Settings, choose for each platform. You can also choose differently for one post in the editor.

- **Post Timetable** sends the post at the set time. This computer must be on.
- **The platform's scheduler** releases the post itself, even when this computer is off.
  - YouTube and Facebook: once connected, the app fills in their scheduler for you.
  - Instagram and X: they don't let apps do that. The app gives you the text, files and time, and you set it there.

Schedulers only take posts so far ahead: 30 days for Facebook and Instagram, and about 18 months for X. YouTube doesn't publish a limit, so the app uses 2 years. You can change these numbers in Settings. A post beyond the limit stays in the app until the platform accepts the date. Then it goes to the platform's scheduler, or stays with the app, as you choose.

If you schedule something on Instagram or X by hand and then change or delete it in the app, change it there too. The app reminds you.

## Reschedule

- Drag a post to another day in Month, to another time in Week, or to another hour in Day.
- Open a post and change its date, or use the "later" buttons.
- In List, select several posts and move them together by hours, days or weeks.

## Good to know

- Posts go out only while the app is running and the computer is awake and online.
- In Settings, choose what happens to a post that was due while the computer was off or offline: post it as soon as you're back online, or ask you first. A new setup posts it if it is up to 2 hours late, and asks if it is later than that.
- Late posts and reminders show a desktop alert even when the page is closed. If the test alert in Settings doesn't appear, install `libnotify-bin`.
- If the connection drops at the moment of publishing, the app doesn't try again by itself, so nothing gets posted twice.
- In Settings, choose where photos and videos are kept. **Use my original files** (the default) posts them from where they are and takes no extra space. Keep each file until its post has gone out. **Make a copy in the app** is safer but uses the space twice. Copies are in `~/.local/share/post-timetable/media`, and Settings can delete them some time after posting. The app never deletes your originals.
- Your posts, copies and sign-ins are saved in `~/.local/share/post-timetable`. The sign-ins in there can post as you, so don't share that folder.
