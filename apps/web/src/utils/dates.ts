// Calendar dates are `YYYY-MM-DD` strings everywhere; string order is date order.

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const LONG_MONTHS = [
  "January",
  "February",
  "March",
  "April",
  "May",
  "June",
  "July",
  "August",
  "September",
  "October",
  "November",
  "December",
];
export const WEEKDAYS = [
  "Monday",
  "Tuesday",
  "Wednesday",
  "Thursday",
  "Friday",
  "Saturday",
  "Sunday",
];

export { LONG_MONTHS };

function pad(value: number): string {
  return String(value).padStart(2, "0");
}

function iso(date: Date): string {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

function parts(date: string): [number, number, number] {
  const [year, month, day] = date.split("-").map(Number);
  return [year ?? 0, month ?? 1, day ?? 1];
}

export function today(): string {
  return iso(new Date());
}

export function addDays(date: string, days: number): string {
  const [year, month, day] = parts(date);
  return iso(new Date(year, month - 1, day + days));
}

/** The first day of the month `months` after the one of `date`. */
export function monthStart(date: string, months = 0): string {
  const [year, month] = parts(date);
  return iso(new Date(year, month - 1 + months, 1));
}

export function monthEnd(date: string): string {
  return addDays(monthStart(date, 1), -1);
}

/** 1 for Monday to 7 for Sunday. */
export function weekday(date: string): number {
  const [year, month, day] = parts(date);
  return new Date(year, month - 1, day).getDay() || 7;
}

/** The Indian financial year starts on 1 April. */
export function financialYearStart(date: string): string {
  const [year, month] = parts(date);
  return `${month >= 4 ? year : year - 1}-04-01`;
}

/** `18 Dec 2026`. */
export function longDate(date: string): string {
  const [year, month, day] = parts(date);
  return `${day} ${MONTHS[month - 1]} ${year}`;
}

/** `18 Dec`, with the year when it is not `year`. */
export function shortDate(date: string, year = today().slice(0, 4)): string {
  const [own, month, day] = parts(date);
  const text = `${pad(day)} ${MONTHS[month - 1]}`;
  return String(own) === year ? text : `${text} ${own}`;
}

/** `Dec`. */
export function monthName(date: string): string {
  return MONTHS[parts(date)[1] - 1] ?? "";
}

/** `Dec 2026`. */
export function monthYear(date: string): string {
  return `${monthName(date)} ${date.slice(0, 4)}`;
}

/** `December 2026`. */
export function longMonth(date: string): string {
  return `${LONG_MONTHS[parts(date)[1] - 1]} ${date.slice(0, 4)}`;
}

/** `1 Apr – 19 Dec 2026`. */
export function rangeLabel(from: string, to: string): string {
  if (from === to) return longDate(to);
  const start = longDate(from);
  return `${from.slice(0, 4) === to.slice(0, 4) ? start.slice(0, -5) : start} – ${longDate(to)}`;
}

/** `19 Dec, 14:02`. */
export function dateTime(timestamp: string): string {
  const date = new Date(timestamp);
  return `${shortDate(iso(date))}, ${pad(date.getHours())}:${pad(date.getMinutes())}`;
}

/** The calendar date of a moment, here. */
export function dayOf(timestamp: string): string {
  return iso(new Date(timestamp));
}

/** `2 h ago`. */
export function ago(timestamp: string, now = Date.now()): string {
  const minutes = Math.max(0, Math.floor((now - Date.parse(timestamp)) / 60_000));
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  return hours < 24 ? `${hours} h ago` : `${Math.floor(hours / 24)} d ago`;
}

/** `1 m 20 s`. */
export function duration(from: string, to: string | null, now = Date.now()): string {
  const end = to === null ? now : Date.parse(to);
  const seconds = Math.max(0, Math.round((end - Date.parse(from)) / 1000));
  if (seconds < 60) return `${seconds} s`;
  return `${Math.floor(seconds / 60)} m ${pad(seconds % 60)} s`;
}
