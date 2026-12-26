export function id(number) {
  return `00000000-0000-0000-0000-${number.toString(16).padStart(12, "0")}`;
}

export function account(number) {
  return `10000000-0000-0000-0000-${number.toString(16).padStart(12, "0")}`;
}

export function day(number) {
  return new Date(Date.UTC(2000, 0, number + 1)).toISOString().slice(0, 10);
}
