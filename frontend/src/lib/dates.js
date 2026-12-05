export function localDate(date = new Date()) {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}-${String(date.getDate()).padStart(2, "0")}`;
}

export function startOfPeriod(type, date = new Date()) {
  const day = new Date(date);
  day.setHours(0, 0, 0, 0);
  if (type === "week") day.setDate(day.getDate() - ((day.getDay() + 6) % 7));
  if (type === "month") day.setDate(1);
  if (type === "year") day.setMonth(0, 1);
  return day;
}

export function shiftPeriod(type, date, direction) {
  const day = startOfPeriod(type, date);
  if (type === "week") day.setDate(day.getDate() + direction * 7);
  if (type === "month") day.setMonth(day.getMonth() + direction);
  if (type === "year") day.setFullYear(day.getFullYear() + direction);
  return day;
}
