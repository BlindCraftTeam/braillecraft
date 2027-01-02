# Chapter 17. Braille Music

BrailleCraft turns a score in the MusicXML format into braille music. MuseScore, Finale, Sibelius, Dorico and many other notation programs can write such a file.

## Opening a score

<!-- index: music!opening a score; MusicXML files; MuseScore -->
1. In the notation program, export the score as MusicXML.
2. In BrailleCraft, choose **File, Open** and pick the file.

The score opens at once as a braille document. It is laid out on the page of new braille documents, which you set in **Global, Embosser Setup**. To change the page size later, change it there and open the score again.

## Choosing how it is laid out

<!-- index: music!layout; Global menu!Music Importer; keyboard music; bar over bar -->
Set these in **Global, Music Importer** before you open the score.

![The Music Importer dialog. Under Several instruments or voices are the choices Each part by itself, which is chosen, and All parts together, as a score. Under Keyboard music are Bar over bar, which is chosen, and Section by section. Below is the check box Include damper pedal marks, which is checked.](../images/music-importer.png "Global, Music Importer")

- **Each part by itself** is for a player or singer, who needs one part. **All parts together** is for a conductor or a student of the score.
- **Bar over bar** puts the right hand above the left, measure by measure. **Section by section** writes some measures of the right hand, then the same of the left.
- Uncheck **Include damper pedal marks** to leave the pedal out.

Songs have a line of words, then the line of notes that goes with it. Chord symbols have a line of their own.

## Checking the result

When a score has a sign BrailleCraft has no braille for, it leaves the sign out, and a message says so. Read the braille music against the score before you give it to a musician.

## Lime and MIDI files

<!-- index: music!Lime files; MIDI files -->
**Edit, Insert File** can keep a Lime or MIDI file inside a document, so that it travels with it. These files are not turned into braille.
