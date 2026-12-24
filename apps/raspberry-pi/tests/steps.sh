# --- every page
A="$T/a"; node sample.mjs "$A"
launch "$A" accounts
size 1280 800; tell "say"; shot month
check "only this user can read the sign-ins" '[ "$(stat -c %a "$A/timetable.json")" = 600 ] && [ "$(stat -c %a "$A")" = 700 ]'
tell "page week" "step 1"; shot week
tell "page day" "today"; shot day
tell "page list" "pick 3"; shot list
tell "page settings" "pick 0"; shot settings
tell "page month" "new" "text A new story every Friday" "on youtube" "on instagram" "on facebook" "in 4000000" "platform x" "platform facebook"; shot editor
tell "save" "say"
check "says what is missing" 'said | grep -q "Fix the points marked in red first."'
xdotool key Escape; sleep .5; shot unsaved; xdotool key Escape; sleep .3; tell "say"
check "Escape twice keeps the editor open" 'said | grep -q "editor true"'
xdotool key Escape; sleep .5; xdotool key Tab Return; sleep .5; tell "say"
check "closes without saving after asking" 'said | grep -q "editor false"'
tell "theme lagoon" "page accounts"; shot accounts
tell "theme blossom" "page month"

# --- the size of the Pi's own touch screen
size 800 480; shot small-month
tell "page day" "wait .3"; shot small-day
tell "page list"; shot small-list
tell "page settings"; shot small-settings
tell "side on" "wait .5"; shot small-side
tell "side off" "new"; shot small-editor
tell "close"; size 1280 800

# --- keyboard
xdotool key ctrl+n; sleep .6; tell "say"
check "Ctrl+N opens a new post" 'said | grep -q "editor true"'
tell "close"; xdotool key ctrl+2; sleep .5; shot key-week
xdotool key ctrl+3; sleep .5; tell "today"

# --- dragging a post to another hour
tell "page day" "today" "step 1" "wait .5"
before=$(json "$A" 'new Date(d.posts.find(p=>p.caption.startsWith("Which ending")).when).getHours()')
xdotool mousemove 700 322; sleep .2; shot drag-start; xdotool mousedown 1; for y in 330 345 370 400 440 460; do xdotool mousemove 702 $y; sleep .12; done; shot dragging; xdotool mouseup 1; sleep 1; shot dragged
after=$(json "$A" 'new Date(d.posts.find(p=>p.caption.startsWith("Which ending")).when).getHours()')
check "dragging changes the hour ($before to $after)" '[ "$before" != "$after" ]'

# --- posting for real, with the user's own file
P="$HOME/Pictures"; mkdir -p "$P/old" "$P/new"; convert ../../macos/Resources/icon.png -background white -flatten "$P/old/story.jpg"; cp ../../macos/Resources/icon.png "$P/old/big.png"
tell "page day" "today" "new" "file $P/old/story.jpg" "wait 1" "text Walk one" "in 65" "say" "save" "wait .5" "say"; shot saved
check "the photo is used where it is, without a copy" 'json "$A" "Object.values(d.media).find(m=>m.name===\"story.jpg\").path" | grep -q old/story.jpg'
mv "$P/old/story.jpg" "$P/new/renamed.jpg"
tell "hide" "say"
check "the window closes and the app stays" 'said | grep -q "open false" && kill -0 $pid'
sleep 75
check "posts once, with the window closed and the photo moved" '[ "$(sent "Walk one")" = 1 ]'
check "found the photo under its new name" 'json "$A" "Object.values(d.media).map(m=>m.path)" | grep -q new/renamed.jpg'
tell "bring" "new" "file $P/old/big.png" "wait 2" "text Walk two" "in 900" "save" "wait .5" "say"
check "a PNG gets a JPG version" 'json "$A" "Object.values(d.media).find(m=>m.name===\"big.png\").type" | grep -q image/jpeg'
tell "new" "file $PWD/clip.mp4" "wait 4" "on youtube" "on x" "title Clip" "text Walk three" "in 3600"; shot video; tell "save" "wait .5" "say"
check "reads a video's length and shape" '[ "$(json "$A" "Object.values(d.media).filter(m=>m.name===\"clip.mp4\").map(m=>[m.w,m.h,Math.round(m.duration),m.thumb])")" = "[ [ 360, 640, 4, true ] ]" ]'
tell "startup on"
check "starts with the Pi" 'grep -q -- --background "$XDG_CONFIG_HOME"/autostart/*.desktop'; cat "$XDG_CONFIG_HOME"/autostart/*.desktop
tell "startup off"
check "or doesn't" '! ls "$XDG_CONFIG_HOME"/autostart/*.desktop >/dev/null 2>&1'

# --- a second copy, and a restart
timeout 5 "$app" --data "$A" > "$T/second.log" 2>&1 & second=$!; sleep 2; shot second
check "a second copy refuses to use the same posts" 'grep -q "already running" "$T/second.log"'
kill $second; quit; launch "$A" - --background
tell "say"
check "starts in the background without a window" 'said | grep -q "open false"'
tell "bring" "page accounts" "wait .5"; shot restarted
check "still signed in after a restart" '[ "$(json "$A" d.accounts.facebook.label)" = "Story House" ]'
quit

# --- the way a user opens it: a second start shows the window of the first
"$app" --background >> "$T/app.log" 2>&1 & pid=$!; sleep 2
check "no window yet" '[ -z "$(window)" ]'
timeout 5 "$app"; sleep 1
check "opening it again shows the window" '[ -n "$(window)" ]'
size 1280 800; shot first
quit

# --- late posts, Night colors
B="$T/b"; node sample.mjs "$B" late
launch "$B" accounts
size 1280 800; sleep .5; shot late
xdotool key Escape; sleep .5; tell "page list" "wait .3"; shot night
tell "open Summer" "wait .3"; shot night-editor
tell "close" "hide" "alert" "wait 1"; shot alert
quit
