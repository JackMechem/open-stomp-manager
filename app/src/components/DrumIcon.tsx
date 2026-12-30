/** A snare drum with two sticks, drawn as the Phosphor icons are (which have none): 256 units, 16 wide lines. */
export default function DrumIcon({ size = 17 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 256 256" fill="none" stroke="currentColor" strokeWidth={16} strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <ellipse cx="128" cy="116" rx="96" ry="36" />
      <path d="M32 116v68c0 20 43 36 96 36s96-16 96-36v-68" />
      <path d="M80 147v68M176 147v68" />
      <path d="M116 108 44 32M140 108l72-76" />
    </svg>
  );
}
