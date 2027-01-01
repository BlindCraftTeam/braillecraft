-- Option+semicolon: keyboard focus (and with it the VoiceOver cursor) to the translated line, and back to the editing
-- area.
on run
	set parts to my needDoc()
	if parts is missing value then return
	set {w, area, statusLine, trans} to parts
	tell application "System Events"
		set onTrans to false
		if trans is not missing value then
			try
				set onTrans to focused of trans
			end try
		end if
	end tell
	if not onTrans and trans is missing value then
		set trans to my showTranslatedLine()
		if trans is missing value then
			my speak("translated line not available")
			return
		end if
		my speak("turning on translated line")
	end if
	-- F7, the program's own key, as the system gives no focus to a field that is not editable when a script asks. The
	-- program leaves F7 alone while the Option key of this key is still held, so it is pressed until the focus moved.
	-- VoiceOver says where the cursor came to.
	repeat 6 times
		tell application "System Events" to key code 98
		delay 0.3
		tell application "System Events"
			set here to onTrans
			try
				set here to focused of trans
			end try
		end tell
		if here is not onTrans then return
	end repeat
end run
