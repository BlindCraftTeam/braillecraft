#!/bin/bash
# macOS: Command+Q with a changed document asks to save it, and Cancel leaves the program open. The keys are typed
# through System Events, as a person's are, to the program at $1; pictures and window names go in the folder $2.
exe=$1 out=$2 port=47555
mkdir -p "$out"
"$exe" --control $port 2> "$out/program.txt" & pid=$!
key=
for _ in $(seq 40); do
  key=$(find ~/Library/Preferences/BrailleCraft ~/Library/Application\ Support/BrailleCraft -name "control-$port.key" 2> /dev/null | head -1)
  [ -n "$key" ] && break
  sleep 1
done
[ -n "$key" ] || { echo "the program did not start"; exit 1; }
keys() { osascript -e "tell application \"System Events\" to $1" || echo "keys not typed: $1"; }
windows() { echo "$1: $(osascript -e "tell application \"System Events\" to get name of windows of (first process whose unix id is $pid)" 2>&1)"; }
ask() {
  python3 - "$key" $port "$@" <<'PY'
import json, socket, sys
key, port, method, params = open(sys.argv[1]).read().strip(), int(sys.argv[2]), sys.argv[3], json.loads(sys.argv[4])
s = socket.create_connection(("127.0.0.1", port), 20)
f = s.makefile("rw")
f.write(json.dumps({"id": 1, "method": method, "params": params, "key": key}) + "\n")
f.flush()
print(method, f.readline().strip()[:300])
PY
}
sleep 5
osascript -e "tell application \"System Events\" to set frontmost of (first process whose unix id is $pid) to true"
windows "at the start"
keys "key code 53"   # Escape: Embosser Setup, which opens when no embosser is set up
sleep 2
ask new_document '{}'
ask type_text '{"text":"Not saved yet"}'
sleep 1
windows "before Command+Q"
keys 'keystroke "q" using command down'
sleep 4
screencapture -x "$out/quit.png"
windows "after Command+Q"
kill -0 $pid 2> /dev/null || { echo "FAILED: Command+Q ended the program without a question"; exit 1; }
keys "key code 53"   # Escape: Cancel in the question
sleep 3
screencapture -x "$out/cancel.png"
windows "after Cancel"
kill -0 $pid 2> /dev/null || { echo "FAILED: the program ended after Cancel"; exit 1; }
ask list_documents '{}'
kill $pid
echo "Command+Q asks first, and Cancel keeps the program open"
