
export function enableCRT() {
  document.body.classList.add('crt-enabled');
}

export function disableCRT() {
  document.body.classList.remove('crt-enabled');
}

export function toggleCRT(): boolean {
  const isEnabled = document.body.classList.toggle('crt-enabled');
  return isEnabled;
}

export function isCRTEnabled(): boolean {
  return document.body.classList.contains('crt-enabled');
}
