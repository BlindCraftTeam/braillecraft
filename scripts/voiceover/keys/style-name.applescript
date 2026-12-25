-- Option+8: the current style; pressed twice quickly in a table, the row and column.
on run
	set parts to my needDoc()
	if parts is missing value then return
	set {w, area, statusLine, trans} to parts
	set s to my statusText(statusLine)
	set r to my tableNumbers(s, "Row")
	set c to my tableNumbers(s, "Col")
	if my pressedTwice("style") and r is not {} and c is not {} then
		my speak("Row " & (item 1 of r) & " Column " & (item 1 of c))
		return
	end if
	if my inTable(s) then
		my speak(my tableName(s))
	else
		set styleName to my afterLabel(s, my uiWord("Current Style:"))
		if styleName is "" then set styleName to "not in document window"
		my speak(styleName)
	end if
end run
