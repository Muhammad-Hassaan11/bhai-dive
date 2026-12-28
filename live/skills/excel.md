words: excel, spreadsheet, sheet, workbook, hisaab, khata
- Plan the columns first: what one row is, then its headings. One table starts in A1 with one row of headings and no empty rows inside.
- Real data: type it as one table. Many rows of made up data: fill with a formula and "freeze":true, and say it is made up.
- Totals are formulas, never typed numbers: =SUM(B2:B31), =AVERAGE(), =COUNTIF(C2:C31,"Paid"), =SUMIF(B2:B31,"Tea",D2:D31), =IFERROR(A2/B2,0). Put the summary two columns to the right of the table, with a label left of every number.
- Lookups: =XLOOKUP(F2,A2:A31,C2:C31,"not found").
- Look: select the headings, ctrl+b. Money: select the numbers, ctrl+shift+4. Column width: ctrl+a, then keys alt+h, o, i one after another. Filters: ctrl+shift+l.
- After each formula read the cell back. #NAME? is a spelling mistake, #REF! a lost cell, #DIV/0! a division by nothing. Correct it before going on.
- An existing file of the owner: add new columns or a new sheet (shift+f11). Never type over their numbers unless they asked for that.
- Finish by checking one total against two or three rows yourself.
