Attribute VB_Name = "BrailleCraft"
' BrailleCraft's Word add-in (packaging/word/make_dotm.py builds BrailleCraft.dotm from this file).
'
' MarkPrintPageBreaks puts a comment "PageBreak:<n>" at the start of every page of the active document from the
' second on, <n> the page's number as Word shows it. BrailleCraft's Word import reads such a comment as a print page
' break with that number (crates/bc-core/src/word.rs, w:commentReference), so a document saved after the macro has
' run brings Word's own pagination into the braille document. RemovePrintPageBreakMarks takes the comments away.
' INFERENCE: BrailleCraft's own design; the marker form is the one the import already reads.
Option Explicit

Private Const MARK As String = "PageBreak:"

Public Sub MarkPrintPageBreaks()
    Dim doc As Document
    Dim starts() As Range
    Dim numbers() As Long
    Dim pages As Long
    Dim n As Long
    Set doc = ActiveDocument
    RemovePrintPageBreakMarks
    doc.Repaginate
    pages = doc.Content.Information(wdNumberOfPagesInDocument)
    If pages < 2 Then
        MsgBox "The document has only one page; no page breaks were marked.", vbInformation, "BrailleCraft"
        Exit Sub
    End If
    ' Every page start is found before any comment is added, so the comments cannot move a page start.
    ReDim starts(2 To pages)
    ReDim numbers(2 To pages)
    For n = 2 To pages
        Set starts(n) = doc.GoTo(What:=wdGoToPage, Which:=wdGoToAbsolute, Count:=n)
        starts(n).Collapse wdCollapseStart
        numbers(n) = starts(n).Information(wdActiveEndAdjustedPageNumber)
    Next n
    For n = 2 To pages
        doc.Comments.Add Range:=starts(n), Text:=MARK & numbers(n)
    Next n
    MsgBox "Marked " & (pages - 1) & " page breaks. Save the document and open it in BrailleCraft.", vbInformation, "BrailleCraft"
End Sub

Public Sub RemovePrintPageBreakMarks()
    Dim i As Long
    With ActiveDocument.Comments
        For i = .Count To 1 Step -1
            If Left$(.Item(i).Range.Text, Len(MARK)) = MARK Then .Item(i).Delete
        Next i
    End With
End Sub
