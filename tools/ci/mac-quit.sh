#!/bin/bash
# macOS: Command+Q ends the program cleanly, and with a changed document asks to save it first, where Cancel leaves the
# program open. The keys are typed through System Events, as a person's are, to the program at $1; pictures and what
# the program writes go in the folder $2.
exe=$1 out=$2 port=47555
mkdir -p "$out"

keys() { osascript -e "tell application \"System Events\" to $1" || echo "keys not typed: $1"; }
windows() { echo "$1: $(osascript -e "tell application \"System Events\" to get name of windows of (first process whose unix id is $pid)" 2>&1)"; }
running() { kill -0 $pid 2> /dev/null; }
fail() { echo "FAILED: $1"; running && kill $pid; exit 1; }
start() {
  "$exe" --control $port 2> "$out/$1.txt" & pid=$!
  for _ in $(seq 40); do
    key=$(find ~/Library/Preferences/BrailleCraft ~/Library/Application\ Support/BrailleCraft -name "control-$port.key" 2> /dev/null | head -1)
    [ -n "$key" ] && break
    sleep 1
  done
  [ -n "$key" ] || fail "the program did not start"
  sleep 5
  osascript -e "tell application \"System Events\" to set frontmost of (first process whose unix id is $pid) to true"
  windows "at the start"
  keys "key code 53"   # Escape: Embosser Setup, which opens when no embosser is set up
  sleep 2
}
ask() {
  python3 - "$key" $port "$@" <<'PY'
import json, socket, sys
key, port, method, params = open(sys.argv[1]).read().strip(), int(sys.argv[2]), sys.argv[3], json.loads(sys.argv[4])
s = socket.create_connection(("127.0.0.1", port), 20)
f = s.makefile("rw")
f.write(json.dumps({"id": 1, "method": method, "params": params, "key": key}) + "\n")
f.flush()
answer = f.readline().strip()
print(method, answer[:300])
sys.exit("error" in json.loads(answer))
PY
}

start changed
ask document.new '{"kind":"print"}' || fail "no new document"
ask text.insert '{"text":"Not saved yet"}' || fail "no text"
sleep 1
windows "before Command+Q"
keys 'keystroke "q" using command down'
sleep 4
screencapture -x "$out/quit.png"
windows "after Command+Q"
running || fail "Command+Q ended the program without a question"
keys "key code 53"   # Escape: Cancel in the question
sleep 3
screencapture -x "$out/cancel.png"
windows "after Cancel"
running || fail "the program ended after Cancel"
ask document.text '{}' || fail "the document is gone"
kill $pid
wait $pid 2> /dev/null

# Several times: a timer still running as the window goes would crash only when it ticks at that moment.
for n in 1 2 3 4; do
  start "unchanged$n"
  keys 'keystroke "q" using command down'
  for _ in $(seq 10); do running || break; sleep 1; done
  running && fail "Command+Q did not end the program"
  code=0
  wait $pid || code=$?
  [ $code = 0 ] || fail "the program ended with code $code"
done
echo "Command+Q asks first, Cancel keeps the program open, and with nothing to save it ends cleanly"
