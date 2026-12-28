words: data safai, safai, clean data, clean, cleaning, duplicate, duplicates, saaf, double entries
- The owner's sheet stays as it is. Copy the table first: click a cell in it, ctrl+a, ctrl+c, shift+f11 for a new sheet, ctrl+v. Work only there. Note the number of rows before you start.
- Look for: empty cells, double rows, extra spaces, the same thing spelled in two ways, numbers or dates kept as text, amounts far too large or small, totals inside the data.
- Repair in new columns to the right with fill, so the old value stays beside the new one:
  spaces: =TRIM(CLEAN(A2))   names: =PROPER(TRIM(A2))   number kept as text: =IFERROR(VALUE(SUBSTITUTE(C2,",","")),C2)   phone: =SUBSTITUTE(SUBSTITUTE(D2,"-","")," ","")
- Mark double rows, do not take them out: =IF(COUNTIFS(A$2:A2,A2,B$2:B2,B2)>1,"Double","") with the columns that together make a row unique, such as invoice number and date. The same name alone is not a double.
- A phone or an ID that starts with 0 stays text.
- Never fill an empty cell with a guess. Mark it: =IF(C2="","Missing",""). A date such as 03/04/2026 can be two days: ask which comes first.
- A list without doubles, if wanted, goes on another new sheet: =UNIQUE(A2:F101).
- Finish: rows before and after, how many doubles, empty cells and repairs, and what the owner has to decide. Compare the sum of one amount column before and after. Do not save over the old file.
