words: excel, spreadsheet, sheet, workbook, hisaab, khata
- Plan the columns first: what one row is, then its headings. One table starts in A1 with one row of headings and no empty rows inside.
- Real data: type it as one table. Many rows of made up data: fill with a formula and "freeze":true, and say it is made up.
- Totals are formulas, never typed numbers: =SUM(B2:B31), =AVERAGE(), =COUNTIF(C2:C31,"Paid"), =SUMIF(B2:B31,"Tea",D2:D31), =IFERROR(A2/B2,0). Put the summary two columns to the right of the table, with a label left of every number.
- Lookups: =XLOOKUP(F2,A2:A31,C2:C31,"not found").
- Look: select the headings, ctrl+b. Money: select the numbers, ctrl+shift+4. Column width: ctrl+a, then keys alt+h, o, i one after another. Filters: ctrl+shift+l.
- After each formula read the cell back. #NAME? is a spelling mistake, #REF! a lost cell, #DIV/0! a division by nothing. Correct it before going on.
- An existing file of the owner: add new columns or a new sheet (shift+f11). Never type over their numbers unless they asked for that.
- Finish by checking one total against two or three rows yourself.
- Ready tables, first row as headings:
  Money in and out: Date, Detail, Category, In, Out, Balance. Balance in F2 is =D2-E2, from F3 on =F2+D3-E3
  Sales: Date, Product, Quantity, Price, Total (=C2*D2)
  Dues: Customer, Bill, Paid, Left (=B2-C2), Due date, Status (=IF(D2<=0,"Paid",IF(E2<TODAY(),"Late","Open")))
  Stock: Item, Came in, Sold, Left (=B2-C2), Minimum, Order (=IF(D2<=E2,"Order now",""))
- Month from a date: =TEXT(A2,"yyyy-mm"). Total for one month: =SUMPRODUCT((TEXT(A$2:A$31,"yyyy-mm")="2026-01")*E$2:E$31).
- Share of the total: =E2/SUM(E$2:E$31), then ctrl+shift+5. Growth: =(B3-B2)/B2. Rank: =RANK(E2,E$2:E$31).
- $ before the row keeps a range still while filling down. Forgetting it is the most common mistake.
- Common mistakes: a total row inside the data, units typed into number cells ("5 kg"), two things in one column, merged cells, dates typed as text.
