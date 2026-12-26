/** What the window runs on, for the few things the systems do differently. The unit tests have no web view and count as Windows. */
const agent = typeof navigator === 'undefined' ? '' : navigator.userAgent;

export const isMac = agent.includes('Macintosh');
export const isLinux = agent.includes('Linux');

/** Context for texts that name a part of the system: `key_mac` and `key_linux` come before `key`. */
export const platform = { context: isMac ? 'mac' : isLinux ? 'linux' : undefined };
