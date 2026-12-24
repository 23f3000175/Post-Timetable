# --- every page
A="$T/a"; node sample.mjs "$A"
launch "$A" accounts
tell "size 1360 860" "say"; screencapture -x -o -l "$(grep -o '[0-9]* "(1) Post Timetable"' "$T/app.log" | tail -1 | cut -d' ' -f1)" "$T/pictures/window.png"
tell "size 1014 700"; shot month
check "sign-ins are encrypted on disk" '! grep -q storyhouse "$A/timetable.json" && [ -n "$(json "$A" d.vault)" ]'
tell "page week" "step 1"; shot week
tell "page day" "today"; shot day
tell "page list" "pick 3"; shot list
tell "page settings" "pick 0"; shot settings
tell "page month" "new" "text A new story every Friday" "on youtube" "on instagram" "on facebook" "in 4000000" "beyond x" "say"; shot editor
tell "close" "size 1500 940"; tell "picture pictures/wide" "page week" "step 1"; tell "picture pictures/wide-week" "page month"
tell "theme lagoon" "page accounts" "size 1014 700"; shot accounts
tell "theme blossom" "page month"

# --- keyboard and mouse
osascript -e 'tell application "System Events" to keystroke "n" using command down' && sleep 1.5 && shot shortcut
tell "say" "close"
osascript -e 'tell application "System Events" to keystroke "3" using command down'; sleep 1
osascript -e 'tell application "System Events" to tell process "PostTimetable" to get name of every menu bar item of menu bar 1'
osascript -e 'tell application "System Events" to tell process "PostTimetable" to click menu bar item 1 of menu bar 2' & sleep 1.5; shot menubar; osascript -e 'tell application "System Events" to key code 53'

# --- dragging a post to another hour
command -v cliclick >/dev/null || brew install -q cliclick >/dev/null 2>&1
tell "page day" "today" "step 1" "wait 1"
cliclick -w 60 dd:690,345 dm:690,350 dm:690,370 dm:690,400 dm:690,440 dm:690,470 dm:692,472 du:692,472; sleep 1.5
shot dragged; tell "say"
check "dragging changes the time" '[ "$(json "$A" "new Date(d.posts.find(p=>p.caption.startsWith(\"Which ending\")).when).getHours()")" != 9 ]'

# --- posting for real, with the user's own file
P="$T/photos"; mkdir -p "$P/old" "$P/new"; sips -s format jpeg ../Resources/icon.png --out "$P/old/story.jpg" >/dev/null; cp ../Resources/icon.png "$P/old/big.png"
tell "page day" "today" "new" "file $P/old/story.jpg" "wait 1" "text Walk one" "in 65" "say" "save" "say"
check "the photo is used where it is, without a copy" 'json "$A" "Object.values(d.media).find(m=>m.name===\"story.jpg\").path" | grep -q old/story.jpg'
mv "$P/old/story.jpg" "$P/new/renamed.jpg"
tell "hide" "say"
sleep 75
check "posts once, with the window closed and the photo moved" '[ "$(sent "Walk one")" = 1 ]'
check "found the photo under its new name" 'json "$A" "Object.values(d.media).map(m=>m.path)" | grep -q new/renamed.jpg'
tell "bring" "new" "file $P/old/big.png" "wait 1.5" "text Walk two" "in 900" "save" "say"
check "a PNG gets a JPG version" 'json "$A" "Object.values(d.media).find(m=>m.name===\"big.png\").type" | grep -q image/jpeg'
tell "new" "file $PWD/clip.mp4" "wait 3" "on youtube" "on x" "title Clip" "text Walk three" "in 3600" "say" "save" "say"
check "reads a video's length and shape" '[ "$(json "$A" "Object.values(d.media).filter(m=>m.name===\"clip.mp4\").map(m=>[m.w,m.h,Math.round(m.duration),m.thumb])")" = "[ [ 360, 640, 4, true ] ]" ]'
tell "login on" "login off"
tell "move 60 Walk two" "say"; shot toast
rm "$P/new/renamed.jpg"

# --- a second copy, a restart, and the link from the sign-in page
"$app/Contents/MacOS/PostTimetable" --data "$A" & second=$!; sleep 4
check "a second copy closes by itself" '! kill -0 $second 2>/dev/null'
quit; launch "$A" -
tell "page accounts" "say"
check "still signed in after a restart" 'tell "page list" && [ -n "$(json "$A" d.vault)" ]'
tell "size 1014 700" "page accounts"; shot restarted
quit; launch "$A" - --background
tell "say"; grep . "$T/app.log" | tail -2
shot background
open "posttimetable://open"; sleep 2; tell "say"; shot opened-by-link
quit

# --- late posts, Night colors
B="$T/b"; node sample.mjs "$B" late
launch "$B" accounts
tell "size 1014 700" "say"; shot late
tell "later" "page list"; shot night
tell "open Summer" "say"; shot night-editor
tell "close" "hide" "alert" "wait 1"; shot alert
