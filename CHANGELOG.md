# Changelog

## Unreleased

### Added

- **Timestamps for digital signatures:** set a timestamp server in Preferences ▸ Fill & Sign, and signatures get its timestamp; Sign ▸ Add document timestamp stamps the whole file.
- **Enhance scanned file ▸ Compress** stores grey and colour scans much smaller: the text as a sharp black and white layer, the rest as a small picture.
- **Correct recognized text** suggests corrections for the look-alike letters recognition confuses (rn and m, 0 and o, ë and e), keeping the word's capitals and punctuation; agents get the suggestions from `ocr_words`.
- **Recognize text** can clean up the paper before reading: grey or unevenly lit backgrounds turn white and edge shadows lighten.
- **Enhance scanned file** cleans black and white fax and JBIG2 scans too, keeping their compression.
- **Recognize text** turns upside-down and sideways scans upright far more often, and straightens skews up to 10°.
- **Recognize text** reads Russian, Macedonian, Serbian and other Cyrillic languages, and Greek.
- **Recognize text** reads Albanian, French, German, Polish and 36 more languages written in Latin letters, with ë, ç and the other accents.
- **XFA forms**: barcode fields show their QR Code, PDF417 or Data Matrix, and Submit buttons send the form after asking.
- **All scripts…** shows every script of a document in one editor, to read and change them together.
- **Suggestions in form fields** (Preferences ▸ Appearance, off by default): what you typed before is offered again as you type.
- **Form scripts** can read and set the document's title, author, subject and keywords, read a page's words, and add or remove fields,
  as forms made for Acrobat do.
- **Detect form fields** finds about twice as many fields on printed forms: the cells of tables and ruled forms, choices printed as circles and
  signature lines, and it makes fewer that aren't there.
- **Barcode fields**: Prepare form ▸ Barcode adds a QR Code, PDF417 or Data Matrix. It holds the values of the fields you choose and follows
  them as they are filled in, or a text such as a web address.
- **Sending a form**: a form's Submit button works. Brother Pdfly shows where the form goes and what is in it, and sends it only after your yes;
  you can save the data as a file instead. Field Properties ▸ Actions chooses the format.
- **Document actions**: a document can be given JavaScript to run before it is closed, saved or printed, and after it was.
- **Several actions on one button** or field trigger: Field Properties ▸ Actions adds them one after the other, orders and edits them, and
  a push button runs them all.
- **Export to Word** keeps how a page looks: margins, columns, alignment, fonts, pictures with text around them, lists, page heads and numbers,
  footnotes, and tables with their colours, lines and merged cells. Drawings made of lines are still left out.
- **Export to PowerPoint** makes slides that look like the pages: every text, picture and table where it stands, with its colours, to be moved
  and edited on its own.
- **HTML and Markdown exports** have lists, links to web and mail addresses and better tables, and read columns one after the other. HTML keeps
  the colours of a table's cells and cells over several rows.
- **Word, Excel and PowerPoint files** can be put into Insert pages, Combine files and Create ▸ Multiple files as they are. LibreOffice, which
  has to be installed, converts them in the background.
- **Scanned pages** are exported as text: their text is recognized first, in the background, and the PDF stays as it is. The app says which
  pages were read, and which could not be. Pictures inside a scanned page are left out.
- **Export with options** (File ▸ Export): the format, the pages, whether pictures come along, and whether scans are read and in which language.
  Export to Markdown is in the menu too.
- **Export to Excel** (File ▸ Export): the tables of a PDF with their rows, columns, merged cells and lines, a sheet for each page, and the text
  around them. Amounts and dates are values Excel can count with, and a table over several pages is one. Pictures are left out.
- **A damaged file closes less:** files are first tried, and their pages read and drawn, in separate processes: in the window, Combine, Compare,
  export, text recognition and the folder search. A file or a page that makes the program stop, or takes too much memory, ends only that
  process: the app says which one it was, and your documents stay open.

### Security

- **Linux:** the processes that read a file can no longer write files, read your documents, start programs or open network connections over TCP.

## Brother Pdfly 0.26.0 (2026-12-28)

### Added

- **Grid and guides**, in View ▸ Show/Hide. The grid's spacing is in Preferences. A guide is dragged out of a ruler, or made with New guide;
  dragged off the page it goes. They are not part of the file and don't print.
- **Magnifier**, in View ▸ Show/Hide: a window beside the pointer shows the page under it 2 to 8 times larger, drawn sharp at that size.
- **Web pages** saved as `.html` open as PDF, and go into Combine and Insert pages: their headings, lists, tables and links. Their own look and
  pictures aren't kept, and nothing is fetched from the web.
- **Page transitions** (Organize pages, and Pages in the menu): the effect full screen goes to a page with, and whether it turns pages by itself.
  Until now only the command line and AI apps could set them.
- **Organize pages** also lists Reverse pages and Remove white margins.
- **Form fields of one name:** a text field or list given another's name becomes one field with it, and both show one value. If each holds
  a different value, the app asks you to clear one first.
- **Measure ▸ On every page** gives a drawing scale to all pages at once. A scale such as 1:50 keeps millimetres or centimetres when you measure
  in them; it always changed to metres.
- **Forms** whose scripts look for a plug-in go on, told there is none. The script used to stop there.
- **Snap to grid and guides** lines up shapes, text boxes, form fields, comments and the objects moved in Edit. Hold Ctrl to drag freely.
- **Extract pages** takes odd or even pages only.
- **Links** with Go back, Print and Save as actions work. A press on a link that also ends typing in a field goes no further when the field refuses it.
- **Combine files in Brother Pdfly** is on the right-click menu of pictures in Windows too, and of Dolphin, Nemo and PCManFM on Linux.
- **Set Page Boxes** says which boxes lie outside a new media box.

### Fixed

- **Combine files** keeps more of the tags screen readers use: the language of each file, its attributes and namespaces, and the PDF/UA mark when
  it still holds. Pages of several files mixed together are read in their new order.
- **Forms** made with LiveCycle: times and dates in the format of their field, tooltips, page breaks that don't apply, spaces in rich text, and
  typeface styles.
- **Editing text:** letters with marks in fonts that lack them, words in fonts coded for the Mac, and bold or italic for a part of a paragraph
  that keeps the rest of its look. Joined letters such as ff and ffi are read right in more fonts.
- **Tables** in Word and HTML no longer take in a paragraph well away from them.
- **Extract pages with Delete** doesn't replace a file it wrote before.
- **Text typed in a box** isn't added to another document that a form's script opened meanwhile.
- **Split view:** a file changed on disk is loaded again in both halves.
- **The page scrolls** when the pointer is over a check box or radio button that was just clicked.
- **Lists of results** in Search, Compare and Measure reach their end, and say when there is more than they show.
- **Windows:** a start that can't open a window says why. Print keeps the two-sided choice made in the printer's own window. No dark flash on exit.
- **Comments:** the Eraser keeps the dots of a drawing it doesn't touch, and a copied comment keeps the opacity of its fill.

### Security

- **Linux:** a message that the D-Bus library didn't understand, from any program on the desktop's bus, could cut the app off from it: a screen
  reader lost the window until a restart, and the app no longer followed the desktop's light or dark setting (RUSTSEC-2026-0724).

## Brother Pdfly 0.25.0 (2026-12-27)

### Added

- **Microsoft Store package**, not published yet. The Store updates that copy, so it does not look for updates itself.
- **Accessibility check:** a rule about tables, lists, headings or form fields says "Nothing to check" when the document has none. It said
  "Passed".
- **Split document** can split other files the same way in one go.
- **Cursor coordinates**, in View, says in the status bar where the pointer is on the page, in your unit.
- **Find text and redact:** two new patterns, European national ID numbers (known by their check digits) and IP and MAC addresses, and the last
  2 to 4 characters of a match can stay readable. A page too large to be read whole is named, as text may be left there; Find and the command line
  say so too.
- **Markdown files** (`.md`) open as PDF, and go into Combine and Insert pages: headings become bookmarks, with lists, check boxes, tables, code
  and links.
- **Insert page from clipboard** puts a copied picture, text or page after the selected page.
- **Print ▸ Multiple** can repeat each page over its sheet, keep pages at actual size and fit as many as the paper holds, set the space between
  them and draw crop marks: business cards, labels and tickets. Save as PDF makes the sheets a file.
- **Header & Footer, Watermark and Background** keep their settings under a name, to use again in other documents.
- **Caret browsing**, F7 or View: a text cursor in the page. The arrow keys move it by letters, words, lines and on to the next page, and
  Shift selects.
- **Settings for administrators:** a `policy.json` beside the program fixes scripts, updates, safe view and web links for everybody on the
  computer. See `docs/administrators.md`.
- **Attachments that can run programs**, such as `.exe` and `.lnk`, are saved only after you say so.
- **Safe view** opens a file to be read only, with its scripts, links and attachments off, until you choose Enable editing. Preferences ▸
  Documents and view ▸ Open in safe view: never, files from the internet, or all files.
- **Links to a site you trust** can open without the question: "Always open this site". Preferences lists the sites, and can turn off all web
  and email links.
- **Print ▸ Pages with comments** prints only the pages somebody commented on.
- **Repeat on other pages**, in a comment's menu, copies the selected comments, a redaction mark among them, to the same place on the pages
  chosen.
- **WebP pictures** become PDFs and can be added to pages, also when their name says `.jpg`, as browsers save them. A HEIC or AVIF picture
  is named for what it is when it can't be read.
- **Links to a PDF in the same folder**, as Word writes them, open it, after asking, at the page the link names.
- **Forms sent by email** offer the message in your email app. The form itself is still yours to attach, and the app says so.
- **Automatic tags** also work on pages with links, and typed lists become lists. A page with a link was refused.
- **Accessibility check:** alternate text that is only a file name, "Picture 1" or a single letter is reported.
- **XFA forms:** arcs and circles, patterned fills, shadings along one side and stipples are drawn.
- **Text that runs up or down the page** is edited as it stands: the box, the caret and the typing follow it. The editor used to open
  level, over the text, and too large on turned pages.
- **Links:** the actions after a link's script run once the script is done, and scripts after other actions run too.
- **Sizes on pages with a larger unit:** line widths, borders, dates, marks and signatures are in points as displayed on every page.
- **Grouped comments** move and change together also when the rest of the group is on other pages (documents up to 100 pages).
- **Fill & Sign text with a border** of a width the toolbar doesn't list keeps it when the text is selected.
- **Edited paragraphs** stay one paragraph. Some read back as two or more after an edit: with a wider clip, a kept line break, or a row in
  several pieces.
- **Text boxes** dragged out taller than their text keep their height when the text changes. They still grow for more.
- **Preferences:** a new default zoom, page display or continuous scrolling also applies to files opened before, which kept their old view.
- **Home:** a tool picked there opens on the document last shown, or asks for a file when none is open. Nothing happened before.
- **Headings tagged `H`** are headings in Word and HTML, at the level of the sections they are in.
- **Sign ▸ Remove digital signatures** makes a copy that is no longer signed. The signature fields stay, empty.
- **A drawn or typed signature** can be in blue ink.
- **Watermark ▸ Measured from** places it from any corner, side or the middle of the page.
- **Printing from the command line or an AI app** takes a preset, a file of print settings to use again.
- **Scripts a document runs** after saving, after printing and before closing run.
- **Objects dragged to another page** go there: paragraphs, pictures, added text and groups. They were cut off at the edge of their own page.
- **Export to Text** can follow the document's tags, as a screen reader says them, with alternate text for pictures and a line for each
  table row.
- **Tags panel:** the selected tag is outlined on its pages, with everything in it.
- **Export to SVG:** each page as a drawing, with the text as outlines and pictures embedded.
- **Watched folders**, from the command line: `brother-pdfly-cli watch` runs a script on every PDF put in a folder.
- **Signatures, drawings and picture stamps** can be rotated by any angle, from their menu.
- **Form fields** copied in one document can be pasted into another. They keep their names where those are free.
- **Compare** matches the pages of the two files by their words, so a page put in or taken out no longer makes every page after it differ.
- **Measure ▸ Count:** click things on a page, such as the lights of a plan, to count them by name. The panel keeps the totals. Each mark
  is a comment.
- **Lines and shapes the page draws**, such as a table's rules or a watermark of outlined letters, are selected in Edit with a click or an
  area, and moved, copied and deleted, with the text around them or alone.
- **Search in a folder** (Edit menu, and the Search panel) finds a phrase in every PDF of a folder; a click on a match opens the file there.
- **Bookmarks:** the one you are reading in is highlighted.
- **Scale pages ▸ Keep** gives a page another size and leaves the content at its own, in the middle, at an edge or in a corner.
- **Remove white margins** crops pages to what they show.
- **Align and space out** what is selected together in Edit: text, pictures and lines, by an edge, the middle, or with the same space between.
- **Your own shortcuts:** Help ▸ Keyboard shortcuts changes the keys of every command. **Single keys pick tools** when that is on in
  Preferences: S for a sticky note, U to highlight, L for a line and so on.
- **Replace pages** takes another number of pages than it replaces: further ones are added, the ones left over go.

### Changed

- **About** says what the app is, who made it and where its pages and licences are. The Contributors and Models lists are gone.
- **The minimize, maximize and close buttons** have a new look: clearer under the pointer and when pressed, and sharp at every scale.

### Fixed

- **Narrow windows:** the bars no longer cut off the last modes, the search field and the names at the bottom.
- **Add text:** a click beside a short line of a paragraph starts new text there. It opened the paragraph.
- **"Combine files in Brother Pdfly"** stays in File Explorer's menu for up to 100 selected files. It went away after 15.
- **Text in vertical columns:** numbers set across the column are read, copied and found in it, not as rows of their own.
- **Poster printing:** the preview no longer draws the page's edge as stripes.
- **A page that never finishes drawing** no longer holds up an export, a print or text recognition for ever: it is given up after three
  minutes, and named.
- **Finding form fields** in Arabic and Hebrew forms names each blank after the words on its right.
- **Creating a PDF from many pictures** holds one picture at a time in memory.
- **Patterns** whose artwork is larger than their step are drawn whole. The part past the step was missing, sometimes all of it.
- **Pictures turned by a few degrees** and drawn small keep their thin lines and edges smooth.
- **Editing the same paragraph many times** no longer adds to the page each time.
- **Pages inserted from another form** keep the font of their fields when a value changes. It turned into Helvetica.
- **Reduce File Size** keeps a picture sharp enough for the stamp that shows it largest, not only for the page.
- **XFA forms:** a part that may be absent, and has no data, is left out where no script adds one.
- **Zoom to page level** shows the whole page being read, also from halfway down it.
- **Files from the internet** stay marked as such by Windows when they are saved in place.
- **Window buttons on Windows:** the old Windows title bar no longer flashes when the window is maximized or restored, and Maximize lights
  up and shows its tooltip like the others.
- **JPEG 2000 pictures** with a mask or colours of their own can be copied and exported, and Word, PowerPoint, HTML and RTF files contain them.
- **Hyphens at the end of a row** stay in numbers, names and most compound words ("2019-2021", "well-known") when a paragraph is edited or
  exported.
- **Very large scans** in black and white, such as plans of 300 megapixels, are drawn. They stayed blank.
- **Memory:** pictures take less of it while a page is drawn, a gray or black-and-white scan about a quarter. A file made to use up all the
  memory, by a huge JPEG 2000 picture, a long chain of indexes or one object listed thousands of times, is held to a limit, and the page says
  what was left out.
- **Attachments** are opened without reading the whole file.
- **Damaged files** show the bookmarks, comments and form values of their latest version, open with less memory, and keep their title when
  their end is missing. Some showed older values, or none.

## Brother Pdfly 0.24.1 (2026-12-25)

### Fixed

- **Links and bookmarks** that turn to the next, previous, first or last page, show or hide form fields, or reset the form do so. They only
  said the action was unsupported. A link with several actions runs them all, as one step to undo.
- **Export to Word and HTML** gives a heading the level the document's tags say, up to six levels. It went by the size of the letters only.
- **XFA forms:** fields that share one piece of data change together, and a field or a group of choices bound to data elsewhere in the form
  shows it.
- **Hebrew and Arabic:** a line with long English names or an address between its words is copied and exported in the right order.
- **Print check** measures images written into the page itself and images a pattern paints. A page made of them passed unchecked.
- **Date fields** without a year open their calendar on this year, not on 2000.
- **Layers** named the way some map programs write them show their names.
- **Extract and Split** leave out images a page's own forms only name and never draw, so the files are smaller.
- **Accessibility:** summaries and spans a table takes from a class are read by the check, and go when a layout table is converted. Content
  marked as decorative leaves no trace in large documents either.
- **Create PDF from images:** scanned TIFF pages stored turned or mirrored come out upright, and pictures whose pixels are not square keep
  their shape. On Windows, several pictures picked at once become pages in the order of their names.
- **Edit text in Hebrew:** a line replaced with a shorter one stays at the right edge.
- **Edit text:** when longer text set along the side of a page covers something, the app says so.
- **Header and footer:** the preview shows the page's number, today's date and the Bates number, not their placeholders.
- **Forms:** Ctrl+Enter starts a new line in a field of several lines. It closed the field.
- **XFA forms:** a ticked box shows the mark its form names, a cross where it names none. It was always a check or a dot.
- **Export to Word, PowerPoint, HTML and RTF** says which pages lost content that was nested too deep or too large.
- **Bullets** written the way ReportLab does are read, copied and exported. They were missing.
- **Comments** whose text the file locks can't be reworded.
- **Accessibility check:** a title kept in the document's metadata, as PDF 2.0 asks, counts as its title.
- **Command line and AI tools:** `text_edit` makes part of a text bold or italic without a font being named, and `form_detect_fields`
  measures from the top of the page, as the other tools do. A comment's font size is in points also on pages with a larger unit.
- **Fill & Sign:** the date is written the way the system's region writes it, until another format is picked in Preferences. Text and
  dates keep their size in points on pages with a larger unit.
- **Copy image and Save Image As** take JPEG 2000 pictures. They were refused; one with a mask or special colours still is.
- **Accents typed apart from their letters,** as macOS file names have them, are drawn on the letters in headers, footers, watermarks, text
  boxes and redaction overlay text. They were refused or came out as question marks.
- **Measure:** Make Current Properties Default on a measurement gives its colour, opacity and line width to new ones.
- **Signatures:** a trusted root is recognized also in the copy of it another root signed.
- **Text in reused artwork** is no longer mixed up with the page's own tags, so words are not lost or replaced when copied or counted.
- **Text copied from some older fonts** that name only standard letters is right. It came out as other letters.
- **Images** in JPEG 2000 with premultiplied transparency are drawn in their full colour. They were too dark.
- **Document properties** with line breaks keep them when saved.
- **XFA forms:** a button's script is told whether Shift was held.
- **Comments in a group** move and change colour, width and fill together. Only the one picked did, and the group came apart.
- **Hebrew points** are copied and exported after their letters, whichever the file draws first.
- **Text over a dot leader or a row of spaces** in another size keeps its words, as filled forms have it. The letters came out between the
  dots.
- **Callouts** on pages shown turned have their text upright, and text boxes and callouts keep their size in points on pages with a larger
  unit.
- **Reload:** when a file changes on disk and is read again, the app says so.
- **Edit text** is greyed out for comments whose text the file locks.

## Brother Pdfly 0.24.0 (2026-12-25)

### New

- **Chinese, Japanese, Korean, Arabic, Hebrew, Hindi and Georgian** are drawn in added text, text boxes, form fields, Fill & Sign,
  stamps, headers, footers, watermarks, visible signatures and redaction overlay text, Arabic joined and right to left. They
  came out as question marks or were refused.
- **PDFs made from text files, and comment summaries,** hold the same languages. Text files with them were refused, and
  summaries showed codes in place of the letters.
- **Bold and Times text** draws Japanese in a bold or serif face, and Greek and Cyrillic in bold, beside the rest.
- **Č, ć, đ, ğ, ş, Greek and Cyrillic letters** are drawn in text boxes, Fill & Sign text, headers, footers and
  watermarks, stamp and line captions, and XFA forms. They came out as question marks or were refused.

### Fixed

- **Edit text:** paragraphs that stand right under the edited one without space between them, as LaTeX sets them, move down when it
  grows. The new row was drawn over the first row of the next paragraph.
- **Edit text:** a longer entry of a contents page, a list item or a paragraph over an indented one no longer runs its last words into
  the next. A short heading beside another column wraps in its own column, and text set to the right stays there.
- **Edit text:** condensed text (PowerPoint) keeps the shape of its letters. The edited rows were drawn in narrower ones.
- **Edit text:** a tightly set row of a LaTeX document keeps the spaces between its words. Editing it wrote them as one word.
- **Edit text:** an edited paragraph stays one paragraph when a new row starts with a number such as "10.", or when the row under the
  change was left as it was. It came apart in two for the next edit.
- **Edit text:** when a longer row covers text beside it, the app says so.
- **Edit text:** Romanian, Polish and other accented letters a sans font lacks are drawn in a Latin font, not a Japanese one.
- **Edit text** in files whose fonts have codes of several lengths (made with libHaru) writes the letters that were typed. It wrote
  others.
- **Export to Word, PowerPoint, HTML and RTF:** a paragraph with bold, italic or coloured words that takes several rows stays one paragraph,
  with its words in order. It came out in pieces, some of them out of place.
- **Tables exported to Word and HTML:** cells that stand close together, long cells and cells with a link in them keep their text. Cells were
  merged, or their text was put after the table.
- **Edit text in Hindi, Marathi and Nepali:** existing text can be edited. Its letters join into syllables as they should, in the document's
  own font when the page already shows them and in the bundled Devanagari one otherwise. It was refused.
- **Edit text in Arabic, Persian, Urdu and Hindi:** coloured and bold words keep their look when the paragraph is edited, a selected part
  can be given a colour or made bold, and a justified paragraph stays justified.
- **Edit text:** text made larger on a page that frames it is no longer cut off at the top.
- **Edit text in Arabic, Persian and Urdu:** existing text can be edited. Its letters join and it runs from the right, with numbers and
  English words in their place, on the page and in the box while you type. Words keep the document's own font when the page already shows the
  shapes they need; others are drawn in the bundled Arabic one. It was refused, or came out in separate letters.
- **Edit text:** a letter the document's font lacks sets only its word in another font, not the whole paragraph, and the app says which
  letter it was.
- **Edit text in Arabic:** words with لا and other joined letters are read in the right order; "السلام" opened as "السالم". A line
  with numbers or English in it is one line, not many.
- **Edit text:** a justified paragraph stays justified when its text changes, and can be justified when it mixes bold, colours or
  fonts. It fell back to the left edge, narrower, on the next edit.
- **Edit text:** words that no longer fit on their row run on into the next one. They stood on a short row of their own in the middle
  of the paragraph.
- **Edit text:** an indented paragraph keeps its indent and its rows. Its first row could be taken for a line of its own, grow to the left
  and end up drawn over the row below. Text in fonts without a space keeps its letters' width, and the paragraph stays one after an edit.
- **Edit text:** text that grows inside a banner or a table cell is shown, and wraps at the cell's edge. The new rows were cut off.
- **Edit text:** a paragraph that takes more rows moves what is below it down, as far as the free space goes: text, lines, pictures and
  links. It was written over them. Another column beside it stays. Where there is no room nothing moves, and the app says so.
- **Edit text in tables:** a longer text wraps in its cell, the row gets taller with its borders, and the rest of the table goes down. It
  ran over the next cell or the row below.
- **Edit text:** a justified paragraph is shown justified while you type.
- **Edit text:** a paragraph whose first line is in larger letters is no longer stretched to both edges when it is edited.
- **Edit text:** words that run on into the next row are shown there while you type, not only once the edit is applied.
- **Edit text:** a single word of an edited line can be selected, found and copied, in this and other readers. Only the whole line could
  in Thai, in text with separate accents, and in fonts without a space.
- **Scanned pages:** editing a line of recognised text by its number (command line and AI tools) changes the page. It said it had
  and nothing showed.
- **Edit text in PDFs made on a Mac:** a longer text is no longer cut off at the end of the old one. Every line of such a file is
  drawn in a frame of its own size, which now grows with the text.
- **Edit text:** a letter the PDF's own font lacks is drawn in another font in LaTeX documents too. It was saved but not seen.
- **Redact:** a letter drawn under a mark is removed even when the font gives a wrong size for it. It could stay in the file under the
  mark. Letters of the next line that only reach into the mark stay.
- **Edit text:** typing "i" after "t", or other letters the document's font joins, no longer hides them while you type.
- **Dynamic (XFA) forms** whose pages are grouped in sets show the values they were saved with; they opened empty. Table headings
  in such a set stand in their columns.
- **Scripts in dynamic (XFA) forms** can use the form's shared functions, fill lists, change labels, run each other, and read and
  set a list's choice by its place and a radio group's button. Forms that build their lists that way opened with empty ones, and
  now also set themselves up several times faster. Text in more than one typeface is drawn in each of them. One value a list doesn't have no longer undoes everything the scripts did.
- **Arabic, Hebrew and Persian** go to Word, PowerPoint, HTML and RTF in reading order, from the right. Every word was spelt
  backwards.
- **Damaged files** with a wrong table for thousands of objects open at once. The window froze for minutes.
- **Files over 2 GB** open as fast as they are read. They were searched from end to end first.
- **Pasted text** with invisible characters in it is taken in Add text and Edit text; it was refused. Letters typed with
  separate accents, as Vietnamese often is, are drawn as one.
- **Forms:** ticking one of several check boxes that share a name turns the others off. The first stayed on.
- **Redact and Remove hidden information** also take out content whose type or number the file gives by reference. It could
  stay in the file, hidden under the mark.
- **Edit text:** changing one word no longer shows hidden text beside it, hides visible text, or moves and resizes the words
  after it, and an edited line of a tagged file keeps its tag, so screen readers find it.
- **Edit text:** part of a line written from top to bottom is no longer turned into a row; format the whole line instead.
- **Chinese and Korean** text in fonts the PDF does not carry is drawn in exports and prints. It was left blank.
- **Text recognition** offers every language installed for Tesseract, Albanian among them. Only English could be chosen.
- **Save** asks where to put your changes when the file is marked read-only. It wrote over it.
- **Pages with a broken number** in their size are shown. They were missing.
- **Very deeply nested drawings** that are not shown whole are reported.
- **Greek and Cyrillic text** in a font the PDF does not carry is drawn. It left blank space.
- **Print files (PDF/X)** show spot colours that overprint as they print: what is under them shows through. They hid it.
- **Fonts** that a program stored under the wrong label, and fonts without letter widths, are drawn with their own letters,
  side by side. They came out as another font, or all on one spot.
- **Damaged files:** pages and fonts whose place in the file has to be searched for are found in more files, and saving a
  file that another program had updated carelessly no longer fails or loses a page.
- **Memory:** very large pictures on several pages wait for each other instead of using up the computer's memory.
- A page whose drawn letters draw themselves opens at once; it could take half a minute.
- **Copying, Find and reading text** go down one column and then the next on pages set in two or more columns, and use
  the corrected words a tagged file gives for a line, as good scans do. Export to Word and HTML writes those words too.
- **Vertical Chinese and Japanese** written without a vertical font, as in many scans, is selected and copied down its
  columns, not across them.
- **Edit text:** the cells of a table without lines are selected one by one, not as one long line.
- **Forms:** the mouse wheel over a long field scrolls its text before the page.
- **Find text and redact** no longer freezes the window on long documents: it runs in the background, with progress and
  Cancel.
- **XFA forms:** buttons and checks that look up a signature box or reset fields through the document work.
- **Layers:** comments and form fields on a layer that is switched off are hidden with it.
- **Combine Files, Extract, Split and Insert from File** keep the tags of tagged files, so screen readers still read the result in order.
- **Compare Files** no longer freezes the window: longer files are compared in the background, with progress and Cancel.
- **Signatures:** a document locked by "Lock document after signing" is not signed again, which would have made the first
  signature invalid, and later changes to it are reported.
- **XFA forms:** fields and repeating rows that name their data by a path (`$.ORDER.NUMBER`) show it. They were empty.
- **XFA forms** show numbers through their format (`$1,234.50`), not as they are stored (`1234.50000000`).
- **Export to Word, HTML, RTF and PowerPoint** leaves out text and pictures on layers that are switched off.
- **XFA forms:** answers in sections without a data group of their own show, and the buttons that add or remove a table
  row work in forms made with Designer's usual script.
- **Redaction** of part of a table drawn as one shape leaves the lines the mark does not touch. A line under the mark
  still goes whole.
- **Extract and split** keep pictures that a stamp, a pattern, a mask or a drawn font uses.
- **Windows:** a management tool that installs as the system account is told to pass `ALLUSERS=1`, instead of
  installing a copy nobody sees.
- A page with 128 or more overlapping shapes around it is drawn instead of failing.
- **Flatten form fields** keeps what the page shows when the form leaves its drawing to the viewer.
- **Split** never replaces a file the folder already has: the new one gets a free name.
- **Replace image** no longer changes another picture on the page that happened to have the new one's name.
- **Extract, split and combine** keep the names that links and other files call the pages by.
- **Audit redactions** finds grey, coloured and white text under a dark box, not only black text, text hidden under a
  black or white picture (fax, indexed, CMYK and JPEG 2000 ones too) or under a box drawn as a letter, and text that a page draws through a form, as stamps and headers often are.
- **Forms:** radio buttons and check boxes of one group keep marks of their own when one of them is changed.
- A password typed into a damaged form stays out of the saved file after the form is flattened or the field deleted.
- **PDF/A check** also finds fonts that are not embedded when they are written directly in a page's resources.
- **Export to Word and Excel** no longer takes a paragraph far from a table for a row of it.
- Importing form data that is not UTF-8 is refused instead of writing damaged letters into the form.

## Brother Pdfly 0.23.3 (2026-12-23)

### Fixed

- **Redaction** also removes text shown through a transparency mask, finds words on layers that are switched off,
  and leaves no copy of a removed field, comment or picture that a button, a link or a tag still names.
- **Remove hidden information** keeps a title that is drawn by painting through its letters.
- A password typed into a form is no longer in the saved file after the form is flattened or the field deleted.
- Undoing a saved change of protection and saving again writes a file that opens and reads as before.
- Closing or reloading a document asks when a comment or reply is still being typed, and Save keeps it.
- Flattened form fields show in viewers that skipped some of them.
- Duplicated pages keep their links to other pages.
- Picking from a drop-down list runs the form's own check, as typing does.
- **Windows:** each print job runs in a process of its own, so a printer driver that crashes no longer closes the app.
- A page with one absurdly large curve no longer closes the app.

### Changed

- The original project's work of 20 to 23 December: Undo and Redo in the toolbar, Escape leaves a tool one step at
  a time, several form fields move together, a plain click no longer selects a whole scan, exports start in the
  document's folder, and many smaller fixes.

## Brother Pdfly 0.23.2 (2026-12-23)

### New

- **Automatic updates.** At start the app asks GitHub once whether a newer version is out, and with your yes it
  downloads it, checks it, installs it and starts again. Help ▸ Check for updates asks at any time, and Preferences ▸
  General turns the check at start off. The question carries nothing about you or your files. On a Mac the download
  page opens instead.
- **Linux and macOS.** AppImage, .deb, .rpm and .tar.gz for Linux (x86-64 and ARM64) and a disk image for macOS.

### Changed

- **Much faster on Windows without a graphics driver,** as in a virtual machine: menus and panels answer several times
  sooner on AMD processors.

## Brother Pdfly 0.23.1 — first release (2026-12-22)

The first version of **Brother Pdfly**, the PDF app of **Brother Workly Office**, created by Diar
Fazliu. It includes open-source code under MIT OR Apache-2.0, whose notices are kept in
[NOTICE](NOTICE) and [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

### New

- **Brother Workly Office Setup** (`apps/workly-setup`), the suite's installer: choose the apps,
  for yourself or for everyone, the folder and a Desktop shortcut. The
  **offline** setup carries the packages; the **online** one downloads only the chosen apps from the
  release and checks each against the SHA-256 it was built with before running it. Apps that are
  not out yet (Slidely, Docly, Sheetly, Notely) are listed as coming soon and cannot be chosen.
- **Side panel with tabs:** Comments, Pages and Layers are tabs, and More opens the other panels. The
  icon column is gone: the page box, zoom and page display are in the status bar, which also opens
  and closes the panel. The panel keeps its width per document.
- **Sharper small text.** On screen, small text stands on the pixel rows, so it no longer looks soft
  at 1080p and 1440p. Print and export are unchanged.
- **Swiss paper layout:** the suite mark in the title bar; the menus with the command search in the
  middle and Save and Print at the end; the modes on their own row; a status bar; the All tools list in groups.
- **New icons** for the whole suite by Diar Fazliu: Pdfly in teal, and Slidely, Docly, Sheetly and
  Notely in Setup.
- **Even menus.** Every menu row has the same height, and the empty strip over the side panels is gone.
- **Faster menus.** Moving through an open menu no longer rebuilds every menu on each pointer move.
- **Albanian and Macedonian OCR.** Recognize text reads Albanian (ë, ç) and Macedonian through
  Tesseract when it and its language data (`sqi`, `mkd`) are installed.
- **Mode strip:** All tools · Comments · Organize · Edit · Fill & Sign · Protect · Convert. Each
  tab opens its own tools. Organize shows as current whenever the page grid is open. Every mode can
  be the default workspace (Preferences).
- **Recovered documents are marked.** A document brought back after an unexpected close shows a
  clock on its tab and says so in the tooltip until you save or close it.
- **Help ▸ Report a problem** opens Brother Pdfly's issue tracker.

### Changed

- **Brother Pdfly design.** The app has its own colours: "Brother blue" with cool neutrals, in
  light and dark. Every text and control colour pair is checked for contrast (4.5:1 for text, 3:1
  for controls) by a test.
- **Menus and the command palette** (Ctrl+K) mark the active row with a tint, so its path and
  shortcut stay readable.
- **Page box:** a page label such as "Cover" shows whole instead of being cut off.
- **Name and identity.** Window titles, About, the home screen, the CLI, MCP and the files the app
  writes (PDF Producer, signatures, Word/RTF exports, print jobs) say Brother Pdfly. The binaries
  are `brother-pdfly` and `brother-pdfly-cli`. The app ID is
  `io.github.whatsthatbrother.BrotherPdfly`.
- **Own folders.** Settings, recovery, logs and the dictionary are Brother Pdfly's
  (`%APPDATA%\Brother Pdfly`, `~/.config/brother-pdfly`, portable `BrotherPdflyData`). The override variable is `BROTHER_PDFLY_CONFIG_DIR`, and the
  default AI-agents folder is `Documents/Brother Workly Office/Agents/Brother Pdfly`.
- **Windows installer:** its own UpgradeCode. It installs to `Program Files\Brother Workly Office\Brother Pdfly`, and the context menus say
  "Edit with Brother Pdfly".
- **Translations:** every interface language, Albanian included, works under the new name.

### Removed

- The ArtCraft logos (trademarks), the community card, the Discord button and command.
- **Automatic updates** are off for now. Help ▸ Check for updates opens the Releases page.
- The nightly channel, release, signing and notification workflows this code came with.

### Fixed

- The headless screenshot tool (`examples/shot.rs`) installs the interface runtime, so it no longer
  stops on its first frame.
- The upstream "PrintCraft" folder migration no longer moves another app's data.

### Checked

- pdf.js corpus sweep (989 damaged and unusual PDFs, release CLI): **0 crashes, 0 regressions**.
- `cargo clippy --workspace --all-targets`: 0 warnings. `cargo deny`: advisories, licences, bans
  and sources OK.
- Tests of every crate pass. The only exceptions are the OCR tests, which need the recognition
  models (`cargo xtask models`), and one test that can't run as root.

### Known limits (backlog)

- The built-in OCR engine reads only unaccented Latin. For Albanian, use Tesseract (above).
- Editing existing text is fragile on some real-world files (tables, columns, rotated text, some
  subset fonts).
- Pages are drawn by the vendored hayro renderer. Against Poppler, 229 test files differ by 2.2% of
  pixels on average; it is not yet compared with Acrobat.
- A file is held in memory whole: about its own size to read it, and twice that while editing. A file near
  1 GB needs that much free memory; the number of pages matters less.
- The Windows build is not code-signed, so Windows SmartScreen will warn on first run.
