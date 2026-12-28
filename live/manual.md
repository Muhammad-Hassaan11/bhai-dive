## mouse | *
- Click a control by its id. The number is the first thing on its line in Controls.
- One click presses buttons, links, tabs, menus and boxes. "count":2 opens files and folders on the desktop and in File Explorer, and selects one word in text. "button":"right" opens a menu of choices.
- Click a field before typing in it, unless its line already says focused.
- Not on the list? Scroll toward it, or open the menu or tab that holds it. Do not guess a position while a listed control will do.
- scroll 5 moves about one screen down, -5 up. Put id or x,y over the part that should move.
- drag moves files, sliders and shapes, and selects from one point to another.

## keyboard | *
- type writes text into the focused field. key presses keys together, joined with +, such as ctrl+shift+s. One key action is one press.
- Finish a field with key enter or tab, never by adding a line break to a single line field.
- ctrl+a selects all, ctrl+c copies, ctrl+x cuts, ctrl+v pastes, ctrl+z undoes, ctrl+y redoes, ctrl+f finds, ctrl+s saves, ctrl+p prints.
- To replace what a field holds: click it, key ctrl+a, then type the new text.
- tab goes to the next field, shift+tab back, space ticks a box, esc closes a menu or a small window, alt+f4 closes the program, alt+tab changes window.
- Arrow keys, home, end, ctrl+home and ctrl+end move the cursor. Hold shift as well to select.

## browser | chrome msedge firefox brave opera
- Go to a page with open_url. Search with open_url https://www.google.com/search?q=words+joined+with+plus
- ctrl+l selects the address bar, ctrl+t new tab, ctrl+w closes the tab, ctrl+tab next tab, alt+left goes back, f5 reloads.
- A result opens with one click on its title. Skip results marked Sponsored or Ad.
- Do not use ctrl+f to read. Its small box comes in front and hides the page from you. On Wikipedia the facts are in the box at the top right, one or two scrolls down.
- Read a page by scrolling until the end or until you have what the step needs.
- Cookie notice: Reject all or Necessary only. If the page is readable, ignore the notice.
- "Who's using Chrome?" lists profiles. Click "Open <name> profile" for the one the owner named. If none or several match, ask.
- To change profile use the round button at the top right of the window, never the taskbar or tray.

## youtube | youtube
- Judge a video by its description and transcript, not its title. Press more under the video, then Show transcript, and scroll through it.
- Open each further video in a new tab with ctrl+t. Put title, channel, link and key points in note before leaving.
- k plays and pauses, m mutes, f is full screen.

## word | winword word
- Type where the cursor is. ctrl+end goes to the end of the document.
- ctrl+b bold, ctrl+e center, ctrl+l left, ctrl+1 single spacing, ctrl+alt+1 makes a heading, ctrl+enter starts a new page.
- f12 opens Save As. Type the file name there, then key enter. ctrl+s alone overwrites the open file.
- The ribbon tabs Home, Insert, Layout and References hold the rest.

## excel | excel
- Jump to a cell: key ctrl+g, type B5, key enter. Or click the Name Box, type B5, key enter.
- Type a value, then enter goes down and tab goes right. Formulas start with =, such as =SUM(B2:B9).
- f2 edits a cell, esc leaves without changing it. ctrl+shift+l adds filters, alt+f1 makes a chart from the selection, ctrl+shift+4 is currency.
- Readable text gives the whole sheet as Excel sees it, wherever it is scrolled: the cells such as "A2 = Jupiter", how many rows and cells of a long table are filled, and every chart. No need to scroll, zoom or jump around to check. Compare it with what was asked and correct any cell that is missing or wrong before you tick the step. A formula shows its result there.
- A whole table can go in with one type: select the first cell, then put a tab between columns and a new line between rows.
- Document Recovery shows files Office saved after a crash. They belong to the owner. Leave the pane alone. If a box asks about them, choose "Yes, I want to view these files later".
- Read the cell back after typing. f12 opens Save As.
- Sample data for many rows: never type the rows one by one. Type the headings in A1 with tabs between them, then use fill with "freeze":true for each column, then type one summary table with formulas beside it, then use chart for each part of the summary. Say that the data is made up.
- A tested set of school marks for 100 students. Use these actions in this order, in four replies. Change words and numbers when the owner asks for other columns.
  Reply 1, on an empty sheet: click the Name Box, type A1, key enter, then
  {"type": "type", "text": "Roll No\tName\tGender\tClass\tMath\tEnglish\tScience\tUrdu\tComputer\tIslamiat\tTotal\tPercent\tGrade"}
  Reply 2:
  {"type": "fill", "range": "A2:A101", "text": "=ROW()-1", "freeze": true}
  {"type": "fill", "range": "C2:C101", "text": "=CHOOSE(RANDBETWEEN(1,2),\"Boy\",\"Girl\")", "freeze": true}
  {"type": "fill", "range": "B2:B101", "text": "=IF(C2=\"Boy\",CHOOSE(RANDBETWEEN(1,12),\"Ali\",\"Ahmed\",\"Hassan\",\"Bilal\",\"Usman\",\"Hamza\",\"Zain\",\"Omar\",\"Saad\",\"Faisal\",\"Danish\",\"Talha\"),CHOOSE(RANDBETWEEN(1,12),\"Ayesha\",\"Fatima\",\"Sana\",\"Hira\",\"Zainab\",\"Maryam\",\"Amna\",\"Iqra\",\"Nida\",\"Sara\",\"Laiba\",\"Mahnoor\"))&\" \"&CHOOSE(RANDBETWEEN(1,12),\"Khan\",\"Malik\",\"Sheikh\",\"Butt\",\"Qureshi\",\"Raza\",\"Siddiqui\",\"Chaudhry\",\"Mirza\",\"Akhtar\",\"Abbasi\",\"Hashmi\")", "freeze": true}
  {"type": "fill", "range": "D2:D101", "text": "=\"Class \"&RANDBETWEEN(6,10)", "freeze": true}
  {"type": "fill", "range": "E2:E101", "text": "=RANDBETWEEN(35,98)", "freeze": true}
  {"type": "fill", "range": "F2:J101", "text": "=MAX(20,MIN(100,$E2+RANDBETWEEN(-15,15)))", "freeze": true}
  {"type": "fill", "range": "K2:K101", "text": "=SUM(E2:J2)", "freeze": false}
  {"type": "fill", "range": "L2:L101", "text": "=ROUND(K2/6,1)", "freeze": false}
  {"type": "fill", "range": "M2:M101", "text": "=IF(L2>=90,\"A+\",IF(L2>=80,\"A\",IF(L2>=70,\"B\",IF(L2>=60,\"C\",IF(L2>=50,\"D\",\"Fail\")))))", "freeze": false}
  Reply 3: click the Name Box, type O1, key enter, then
  {"type": "type", "text": "Subject\tAverage marks by subject\nMath\t=ROUND(AVERAGE(E2:E101),1)\nEnglish\t=ROUND(AVERAGE(F2:F101),1)\nScience\t=ROUND(AVERAGE(G2:G101),1)\nUrdu\t=ROUND(AVERAGE(H2:H101),1)\nComputer\t=ROUND(AVERAGE(I2:I101),1)\nIslamiat\t=ROUND(AVERAGE(J2:J101),1)\n\t\nGrade\tStudents by grade\nA+\t=COUNTIF(M2:M101,\"A+\")\nA\t=COUNTIF(M2:M101,\"A\")\nB\t=COUNTIF(M2:M101,\"B\")\nC\t=COUNTIF(M2:M101,\"C\")\nD\t=COUNTIF(M2:M101,\"D\")\nFail\t=COUNTIF(M2:M101,\"Fail\")\n\t\nClass\tAverage percent by class\nClass 6\t=IFERROR(ROUND(AVERAGEIF(D2:D101,\"Class 6\",L2:L101),1),0)\nClass 7\t=IFERROR(ROUND(AVERAGEIF(D2:D101,\"Class 7\",L2:L101),1),0)\nClass 8\t=IFERROR(ROUND(AVERAGEIF(D2:D101,\"Class 8\",L2:L101),1),0)\nClass 9\t=IFERROR(ROUND(AVERAGEIF(D2:D101,\"Class 9\",L2:L101),1),0)\nClass 10\t=IFERROR(ROUND(AVERAGEIF(D2:D101,\"Class 10\",L2:L101),1),0)\n\t\nResult\tPass and fail\nPass\t=COUNTIF(L2:L101,\">=50\")\nFail\t=COUNTIF(L2:L101,\"<50\")\n\t\nPercent\tStudents by percent\nBelow 50\t=COUNTIFS(L2:L101,\">=0\",L2:L101,\"<50\")\n50 to 59\t=COUNTIFS(L2:L101,\">=50\",L2:L101,\"<60\")\n60 to 69\t=COUNTIFS(L2:L101,\">=60\",L2:L101,\"<70\")\n70 to 79\t=COUNTIFS(L2:L101,\">=70\",L2:L101,\"<80\")\n80 to 89\t=COUNTIFS(L2:L101,\">=80\",L2:L101,\"<90\")\n90 to 100\t=COUNTIFS(L2:L101,\">=90\",L2:L101,\"<101\")\n\t\nTotal students\t=COUNTA(B2:B101)\nClass average percent\t=ROUND(AVERAGE(L2:L101),1)\nTop student\t=INDEX(B2:B101,MATCH(MAX(L2:L101),L2:L101,0))"}
  Reply 4:
  {"type": "chart", "range": "O1:P7", "kind": "column", "at": "R1"}
  {"type": "chart", "range": "O9:P15", "kind": "pie", "at": "AA1"}
  {"type": "chart", "range": "O17:P22", "kind": "bar", "at": "R17"}
  {"type": "chart", "range": "O24:P26", "kind": "doughnut", "at": "AA17"}
  {"type": "chart", "range": "O28:P34", "kind": "line", "at": "R33"}
  {"type": "chart", "range": "E1:F101", "kind": "scatter", "at": "AA33"}
- The number beside Total students proves how many rows there are. The line "Charts on this sheet" proves the charts. At the end select R1 with the Name Box, so the owner sees them. Do not zoom out.

## powerpoint | powerpnt powerpoint
- ctrl+m adds a slide. Click a "Click to add" box, then type.
- Transitions and Animations are ribbon tabs. Click the slide first, then the effect. f5 presents, esc ends it. f12 opens Save As.

## notepad | notepad
- ctrl+n opens a new window or tab, so start there instead of writing in the owner's text. ctrl+s saves.

## files | explorer
- Double-click opens a folder or file. alt+left goes back, alt+up goes up, f2 renames, ctrl+shift+n makes a folder, ctrl+f searches here.
- ctrl+l selects the address bar. Type a folder path there, then key enter.
- Never empty the Recycle Bin or delete a file unless the goal says so.

## save window | "save as" "save this file"
- Click the File name field, key ctrl+a, type the name, then key enter. If it says the file exists, do not replace it. Choose another name or ask.

## snip | snippingtool screenclippinghost "snipping tool" screenshot snip
- key win+shift+s dims the screen. Next turn, drag from the top left to the bottom right corner of the area. The picture is then on the clipboard, ready for ctrl+v. Take the corners from the area of the canvas you noted before.

## paint | mspaint paint
- Before drawing, put the canvas area in note, such as "Paint canvas area 382,365 to 1534,915". You need it for the screenshot.
- Use one draw action for the whole picture, with the id of the canvas. Give every part a name, a color from Colors and "fill":true for solid shapes. The app chooses the brush, color and fill itself. Do not click Rectangle, Triangle, Oval or other shape tools.
- Order matters: big parts first, then what lies on top. Close each shape. Use 12 or more points for a circle.
- A house on a wide canvas, about 15 parts: walls Orange [[300,900,300,450,700,450,700,900,300,900]], chimney Gray [[590,330,590,180,640,180,640,370,590,330]], roof Red [[260,450,500,150,740,450,260,450]], door Brown [[460,900,460,650,540,650,540,900,460,900]], two windows Turquoise [[340,560,340,680,420,680,420,560,340,560]] and [[580,560,580,680,660,680,660,560,580,560]], sun Yellow as a circle around 120,170, tree trunk Brown, tree top Green as a circle, ground Green as a line from 20,900 to 980,900.
- ctrl+z undoes. Start on an empty canvas. If the owner has a drawing open, ask before changing it.

## excalidraw | excalidraw
- Keys pick a tool for one use: r rectangle, o ellipse, a arrow, l line, t text, v select. Click the empty page once first, so the keys go to it.
- Paste a picture: click the middle of the page, then key ctrl+v. The app then measures it and writes in the notes where the picture and each drawn part are. Use those numbers. Do not scroll or zoom after pasting, or they are wrong.
- If the page already holds drawings, scroll sideways 30 to an empty place first. Never delete what is there.
- A label: key t, click by x,y on empty page beside the picture, type the word, key esc. The text runs to the right from the click, about 14 wide for each letter and 30 tall. Then an arrow: key a, drag from just outside the text to the part, so the arrow never crosses the word. End the arrow on the part's numbers from the notes.
- Labels go outside the picture, left and right, never on top of each other. Do one or two labels in each reply.

## terminal | windowsterminal powershell cmd wt
- Type one command, then key enter, and read the output before the next. The owner approves each command.
- Prefer commands that only read. ctrl+c stops a running command.

## blender | blender
- It has no control list. Build with lines of its Python: use only type actions whose text starts with bpy. The app clicks the right place, opens the console under the 3D view, presses enter and asks Blender what is in the scene. Do not click, press keys or close the welcome picture yourself.
- One reply can hold up to four type actions, one line in each. The notes then show "Checked in Blender" with every part and its color. That is the proof. If a line had an error, correct that line only.
- Everything after a ; in a line also starts with bpy. Sizes are in metres. The front is toward minus y.
- Use this pattern for every part, so it gets its name and its color: add; scale; name; material; color. Lines of a tested house, in this order. The second line turns on the colors and turns the view to the front, so never leave it out. Copy them exactly for a house, and change numbers, names and colors for other things:
  bpy.ops.object.select_all(action="SELECT"); bpy.ops.object.delete()
  bpy.data.screens["Layout"].areas[3].spaces[0].shading.color_type = "MATERIAL"; bpy.data.screens["Layout"].areas[3].spaces[0].overlay.show_overlays = False; bpy.data.screens["Layout"].areas[3].spaces[0].region_3d.view_rotation = (0.782,0.611,0.075,0.096); bpy.data.screens["Layout"].areas[3].spaces[0].region_3d.view_location = (0.3,0,1.9); bpy.data.screens["Layout"].areas[3].spaces[0].region_3d.view_distance = 14
  bpy.ops.mesh.primitive_cube_add(size=1, location=(0.5,0,-0.05)); bpy.context.object.scale = (14,7,0.1); bpy.context.object.name = "Ground"; bpy.context.object.data.materials.append(bpy.data.materials.new("Ground")); bpy.context.object.active_material.diffuse_color = (0.05,0.45,0.1,1)
  bpy.ops.mesh.primitive_cube_add(size=1, location=(0,0,1.2)); bpy.context.object.scale = (4.4,3,2.4); bpy.context.object.name = "Walls"; bpy.context.object.data.materials.append(bpy.data.materials.new("Walls")); bpy.context.object.active_material.diffuse_color = (1,0.25,0.02,1)
  bpy.ops.mesh.primitive_cylinder_add(vertices=3, radius=1, depth=3.6, location=(0,0,2.9), rotation=(1.5708,0,0)); bpy.context.object.scale = (3.1,1,1); bpy.context.object.name = "Roof"; bpy.context.object.data.materials.append(bpy.data.materials.new("Roof")); bpy.context.object.active_material.diffuse_color = (0.85,0.02,0.03,1)
  bpy.ops.mesh.primitive_cube_add(size=1, location=(1.4,0,3.5)); bpy.context.object.scale = (0.6,0.6,1.5); bpy.context.object.name = "Chimney"; bpy.context.object.data.materials.append(bpy.data.materials.new("Chimney")); bpy.context.object.active_material.diffuse_color = (0.25,0.25,0.25,1)
  bpy.ops.mesh.primitive_cube_add(size=1, location=(0,-1.5,0.6)); bpy.context.object.scale = (0.9,0.12,1.2); bpy.context.object.name = "Door"; bpy.context.object.data.materials.append(bpy.data.materials.new("Door")); bpy.context.object.active_material.diffuse_color = (0.3,0.12,0.05,1)
  bpy.ops.mesh.primitive_cube_add(size=1, location=(-1.4,-1.5,1.5)); bpy.context.object.scale = (0.9,0.12,0.6); bpy.context.object.name = "Window 1"; bpy.context.object.data.materials.append(bpy.data.materials.new("Window 1")); bpy.context.object.active_material.diffuse_color = (0,0.4,0.9,1)
  bpy.ops.mesh.primitive_cube_add(size=1, location=(1.4,-1.5,1.5)); bpy.context.object.scale = (0.9,0.12,0.6); bpy.context.object.name = "Window 2"; bpy.context.object.data.materials.append(bpy.data.materials.new("Window 2")); bpy.context.object.active_material.diffuse_color = (0,0.4,0.9,1)
  bpy.ops.mesh.primitive_uv_sphere_add(radius=0.8, location=(-4.3,1,4.4)); bpy.context.object.name = "Sun"; bpy.context.object.data.materials.append(bpy.data.materials.new("Sun")); bpy.context.object.active_material.diffuse_color = (1,0.85,0,1)
  bpy.ops.mesh.primitive_cylinder_add(radius=0.2, depth=1.4, location=(4.6,0,0.7)); bpy.context.object.name = "Tree trunk"; bpy.context.object.data.materials.append(bpy.data.materials.new("Tree trunk")); bpy.context.object.active_material.diffuse_color = (0.3,0.12,0.05,1)
  bpy.ops.mesh.primitive_uv_sphere_add(radius=1.1, location=(4.6,0,2.1)); bpy.context.object.name = "Tree top"; bpy.context.object.data.materials.append(bpy.data.materials.new("Tree top")); bpy.context.object.active_material.diffuse_color = (0.03,0.4,0.07,1)
- The first line empties the scene. Only use it in a new, unsaved file.

## messages | whatsapp telegram gmail outlook messenger slack teams mail
- Check the name at the top of the chat or in To before typing. Write only what the owner asked.
- Enter sends in most chats. The owner approves every send.

## forms | form forms register registration application apply bharo bhar bharna "sign up" "fill in" "fill out"
- Fill only what the owner or their files gave. Ask for the rest and invent nothing.
- Look through the whole form first, one scroll at a time. Note what is required (often marked *) and what you do not know. Ask for everything missing in one question.
- Text fields: one form action for all of them that are in Controls. It clicks, types and reads back each one. Then do the rest one by one.
- Dropdown: click it, look, then click the choice. If the list does not open, click it, type the first letters of the choice and look at its value.
- Radio and checkbox: click only when its value is not already what is wanted. "ticked" and "chosen" mean it is on. Leave newsletters and extra offers off.
- Date: read the format beside the field, such as MM/DD/YYYY, and type it that way. A date box with separate parts takes the digits one part after another.
- File upload: only a file the owner named. Never pick one yourself.
- Never press enter inside a form, it may hand it in. Use tab or click.
- Red text or "required" after going on shows a mistake. Read it and fix that field.
- Terms, declarations and signatures are the owner's to accept. Use ask.
- Before the last button compare every field with what the owner gave. If the owner said not to submit, stop there. If the form should be handed in, click the button and the app asks the owner.
