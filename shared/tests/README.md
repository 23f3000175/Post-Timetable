# Behavior tests

These check that an engine schedules, posts and recovers the way every app should. They use stand-ins for YouTube, Instagram, X and Facebook, so nothing is ever posted for real. They need Node.js 20 or newer.

```
./run.sh "node /path/to/apps/linux/server.js"      Linux
./run.sh /path/to/apps/macos/.build/debug/TestHost macOS
./run.sh /path/to/apps/raspberry-pi/target/debug/testhost Raspberry Pi
```

An engine takes part by offering the same web interface as `apps/linux/server.js` on port 4680. On macOS and Raspberry Pi, `TestHost` and `testhost` do that.

- `platforms.mjs`: the stand-in platforms, on port 9100. It can be told to fail, stall or drop a connection.
- `first-post.mjs`, `posting.mjs`, `after-restart.mjs`: posting, retries, and never posting twice.
- `offline.mjs`: posts that were due while the device was off or offline.
- `schedulers.mjs`: handing posts to the platforms' own schedulers.
- `originals.mjs`, `cleanup.mjs`: using the user's own files, and deleting only the app's copies.
