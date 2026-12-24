# What each platform allows

The apps check these rules before a post is scheduled. When a platform changes one, update it in every app: `Rules.cs` (Windows), `Rules.kt` (Android), `Rules.swift` (macOS), `rules.rs` (Raspberry Pi) and `public/rules.js` (Linux).

| | YouTube | Instagram | X | Facebook |
| --- | --- | --- | --- | --- |
| Text | 5,000 characters, plus a title of up to 100 | 2,200 characters, 30 hashtags | 280 characters, or 25,000 with X Premium | 63,206 characters |
| Photos and videos | Exactly one video | 1 to 10, no GIFs | Up to 4 photos, or one video, or one GIF | Several photos, or one video |
| Other limits | No `<` or `>` in the title or text | Photos between 4:5 and 1.91:1. Reels from 3 seconds to 15 minutes | A link counts as 23 characters, an emoji as 2 | Pages only, not personal profiles |
| Can the app fill in its scheduler? | Yes | No | No | Yes |
| How far ahead its scheduler goes | 730 days (YouTube doesn't publish a limit) | 30 days | 540 days | 30 days |
| Shortest notice for its scheduler | 5 minutes | 30 minutes | 30 minutes | 30 minutes |
| Cost | Free | Free | About $0.015 a post, or $0.20 with a link | Free |

The number of days can be changed in the app's Settings. Costs and limits were last checked in December 2026.
