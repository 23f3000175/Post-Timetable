A="$T/a"; node sample.mjs "$A"
launch "$A" "$T/accounts.json"
tell "size 1360 800" "say"; shot month
check "no sign-in is stored in the open" '! grep -q storyhouse "$A/timetable.json" && [ -n "$(json "$A" d.vault)" ]'
tell "page week" "step 1"; shot week
tell "page day" "today" "step 1"; shot day
tell "page list" "pick 3"; shot list
tell "page accounts"; shot accounts
tell "page settings"; shot settings
tell "page month" "new" "say"; shot new-post
tell "close" "open Riftbreak"; shot edit-post
tell "close"
