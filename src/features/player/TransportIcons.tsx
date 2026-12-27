import type { ReactNode } from 'react';

/** The symbols of the player, drawn on a grid of 20 so that at that size every straight edge lies on a whole pixel. */
function Symbol({ size, children }: { size: number; children: ReactNode }) {
  return <svg width={size} height={size} viewBox="0 0 20 20" fill="currentColor" stroke="currentColor" strokeWidth={2} strokeLinejoin="round" aria-hidden="true" focusable="false">{children}</svg>;
}

export const PlayIcon = ({ size }: { size: number }) => <Symbol size={size}><path d="M7 4v12l9.5-6Z" /></Symbol>;
export const PauseIcon = ({ size }: { size: number }) => <Symbol size={size}><rect x="5" y="4" width="2" height="12" /><rect x="13" y="4" width="2" height="12" /></Symbol>;
export const PreviousIcon = ({ size }: { size: number }) => <Symbol size={size}>
  <rect x="3" y="3" width="2" height="14" rx="1" stroke="none" /><path d="M16 4v12l-8-6Z" />
</Symbol>;
export const NextIcon = ({ size }: { size: number }) => <Symbol size={size}>
  <rect x="15" y="3" width="2" height="14" rx="1" stroke="none" /><path d="M4 4v12l8-6Z" />
</Symbol>;
