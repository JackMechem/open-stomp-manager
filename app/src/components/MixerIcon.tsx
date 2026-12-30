/** A mixing desk: three channels, each a knob over a fader, in a frame. Drawn as the Phosphor icons are: 256 units, 16
 * wide lines; the knobs and the faders' caps are solid, as outlines of them fill in at this size. */
export default function MixerIcon({ size = 17 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 256 256" fill="none" stroke="currentColor" strokeWidth={16} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <rect x="28" y="28" width="200" height="200" rx="24" />
      <path d="M76 108v88M128 108v88M180 108v88" strokeWidth={12} />
      <g fill="currentColor" stroke="none">
        <circle cx="76" cy="72" r="14" />
        <circle cx="128" cy="72" r="14" />
        <circle cx="180" cy="72" r="14" />
        <rect x="59" y="148" width="34" height="28" rx="6" />
        <rect x="111" y="112" width="34" height="28" rx="6" />
        <rect x="163" y="134" width="34" height="28" rx="6" />
      </g>
    </svg>
  );
}
