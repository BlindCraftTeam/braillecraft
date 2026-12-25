-- Option+T: the current table entry (the table keys of the JAWS scripts; Option with an arrow is not a Keyboard
-- Commander key, so the entry is read after the move).
on run
	set parts to my needDoc()
	if parts is missing value then return
	set {w, area, statusLine, trans} to parts
	set s to my statusText(statusLine)
	if not my inTable(s) then
		my speak("not in a table")
		return
	end if
	set {row, col, rowText} to my caretOf(area)
	set braille to my isBrailleDoc(w)
	set coded to my isCodedView(s)
	-- A braille document's entry is read from the translated line when that is shown, as print.
	if braille and not coded and trans is not missing value then
		set t to my transText(trans)
		if my trimRight(t) is not "" and t is not (my uiWord("Error message 0")) then
			set rowText to t
			set braille to false
		end if
	end if
	set place to my tableNumbers(s, "Col")
	if place is {} then set place to {1, 1}
	set c to item 1 of place
	-- The guide dots: full stops in print, dot 5 in cells.
	set dot to "."
	if braille then set dot to "\""
	set tid to AppleScript's text item delimiters
	-- The translated line keeps the marks between entries.
	if coded or rowText contains "[>]" or rowText contains "[<]" then
		set AppleScript's text item delimiters to {"[<]", "[>]"}
	else if s contains (my uiWord("Linear Table")) then
		set AppleScript's text item delimiters to {"; ", ": "}
	else if s contains (my uiWord("Listed Table")) then
		if braille then
			my speak(my cellsOf(rowText))
		else
			my speak(rowText)
		end if
		return
	else
		-- A row of guide dots of any length is one parting.
		repeat while rowText contains (dot & dot & dot)
			set AppleScript's text item delimiters to dot & dot & dot
			set pieces to text items of rowText
			set AppleScript's text item delimiters to dot & dot
			set rowText to pieces as text
		end repeat
		set AppleScript's text item delimiters to {" " & dot & dot, dot & dot, "  "}
	end if
	set parts2 to text items of rowText
	set AppleScript's text item delimiters to tid
	set cells to {}
	repeat with p in parts2
		set e to my trimRight(my trimLeft(p as text))
		if e is not "" then set end of cells to e
	end repeat
	-- The right-hand page of a two-page table counts its columns from the end of the line.
	if s contains (my uiWord("Two-Page Table")) and not coded then
		set page to my afterLabel(s, my uiWord("Page:"))
		if page is not "" and "13579" contains (character -1 of page) then set c to c - (item 2 of place) - 1
	end if
	set entry to ""
	set n to count of cells
	if (c > 0 and c <= n) or (c < 0 and -c <= n) then set entry to item c of cells
	if braille then
		my speak(my cellsOf(entry))
	else if entry is "" then
		my speak("blank")
	else
		my speak(entry)
	end if
end run
