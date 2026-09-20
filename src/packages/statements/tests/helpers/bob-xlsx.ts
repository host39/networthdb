import { buildZip } from "@tests/statements/helpers/zip-fixtures";

function cell(ref: string, value: string): string {
  const escaped = value.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
  return `<c r="${ref}" t="inlineStr"><is><t>${escaped}</t></is></c>`;
}

function row(index: number, cells: string[]): string {
  return `<row r="${index}">${cells.join("")}</row>`;
}

export async function buildBobWorkbook(sheetName = "MAR_2026"): Promise<Buffer> {
  const sheet = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>
    ${row(1, [
      cell("A1", "Card Type"),
      cell("B1", "RUPAY RUPAY EASY CREDIT CARD"),
      cell("C1", "Card Number"),
      cell("D1", "356132XXXXXX3859"),
    ])}
    ${row(2, [cell("A2", "Statement Date"), cell("B2", "16/03/2026")])}
    ${row(3, [cell("A3", "Statement Period"), cell("B3", "17 Feb, 2026 To 16 Mar, 2026")])}
    ${row(5, [
      cell("A5", "Opening Balance"),
      cell("B5", "Payment/Credits"),
      cell("C5", "New Purchases/Debits"),
      cell("D5", "Closing Balance"),
    ])}
    ${row(6, [cell("A6", "234.00"), cell("B6", "234.00"), cell("C6", ".00"), cell("D6", ".00")])}
    ${row(8, [
      cell("A8", "Date"),
      cell("B8", "Ref. No."),
      cell("C8", "Particulars"),
      cell("D8", "Reward Points"),
      cell("E8", "Source Currency"),
      cell("F8", "Source Amt."),
      cell("G8", "Amount"),
      cell("H8", "Txn Type"),
    ])}
    ${row(9, [
      cell("A9", "18/02/2026"),
      cell("C9", "BBPS-PAYMENT"),
      cell("E9", "INR"),
      cell("F9", "234.00"),
      cell("G9", "234.00"),
      cell("H9", "CR"),
    ])}
    ${row(10, [
      cell("A10", "19/02/2026"),
      cell("B10", "REF123"),
      cell("C10", "UPI-ZOMATO"),
      cell("D10", "12"),
      cell("E10", "INR"),
      cell("F10", "240.70"),
      cell("G10", "240.70"),
      cell("H10", "DR"),
    ])}
    ${row(12, [cell("A12", "Reward Summary At Card Level")])}
  </sheetData>
</worksheet>`;
  const workbook = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheets><sheet name="${sheetName}" sheetId="1" r:id="rId1"/></sheets>
</workbook>`;
  return buildZip([
    { name: "xl/workbook.xml", content: workbook },
    { name: "xl/worksheets/sheet1.xml", content: sheet },
  ]);
}
