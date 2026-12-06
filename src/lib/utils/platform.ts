export type PlatformOS = 'windows' | 'macos' | 'linux';

export function detectPlatformOS(): PlatformOS {
  if (typeof navigator === 'undefined') return 'windows';
  const ua = (navigator.userAgent || '').toLowerCase();
  const plat = (navigator.platform || '').toLowerCase();
  if (plat.includes('mac') || ua.includes('mac os') || ua.includes('macintosh')) return 'macos';
  if (plat.includes('linux') || ua.includes('linux')) return 'linux';
  return 'windows';
}

export const PLATFORM_OS: PlatformOS = detectPlatformOS();
export const IS_MACOS = PLATFORM_OS === 'macos';
export const IS_LINUX = PLATFORM_OS === 'linux';
export const IS_WINDOWS = PLATFORM_OS === 'windows';
