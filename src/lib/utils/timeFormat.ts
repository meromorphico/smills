const MONTHS_SHORT = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

function pad2(n: number): string {
  return n < 10 ? `0${n}` : `${n}`;
}

export function formatShortTime(ts: number): string {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return '';
  const h24 = d.getHours();
  const h12 = h24 % 12 || 12;
  const m = pad2(d.getMinutes());
  const ampm = h24 >= 12 ? 'PM' : 'AM';
  return `${h12}:${m} ${ampm}`;
}

export function formatFullDateTime(ts: number): string {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return '';
  const mon = MONTHS_SHORT[d.getMonth()];
  const day = d.getDate();
  const yr = d.getFullYear();
  const nowYr = new Date().getFullYear();
  const datePart = yr === nowYr ? `${mon} ${day}` : `${mon} ${day}, ${yr}`;
  return `${datePart}, ${formatShortTime(ts)}`;
}

export function formatPreciseDateTime(ts: number): string {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return '';
  const mon = MONTHS_SHORT[d.getMonth()];
  const day = d.getDate();
  const yr = d.getFullYear();
  const nowYr = new Date().getFullYear();
  const datePart = yr === nowYr ? `${mon} ${day}` : `${mon} ${day}, ${yr}`;
  const timePart = `${pad2(d.getHours())}:${pad2(d.getMinutes())}:${pad2(d.getSeconds())}`;
  return `${datePart} ${timePart}`;
}
