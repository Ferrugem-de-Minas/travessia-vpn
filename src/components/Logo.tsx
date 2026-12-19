/** O ícone do app: ponte de pedra em arco, com a luz do outro lado. */
export function Logo({ size = 34 }: { size?: number }) {
  return (
    <svg viewBox="0 0 1024 1024" width={size} height={size} className="logo" aria-hidden="true">
      <defs>
        <linearGradient id="logo-sky" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#28b08e" />
          <stop offset="1" stopColor="#136c58" />
        </linearGradient>
        <linearGradient id="logo-sun" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#ffe7ad" />
          <stop offset="1" stopColor="#f3a835" />
        </linearGradient>
        <linearGradient id="logo-refl" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#f3a835" stopOpacity="0.85" />
          <stop offset="1" stopColor="#f3a835" stopOpacity="0.05" />
        </linearGradient>
        <clipPath id="logo-tile">
          <rect width="1024" height="1024" rx="228" />
        </clipPath>
      </defs>
      <g clipPath="url(#logo-tile)">
        <rect width="1024" height="1024" fill="url(#logo-sky)" />
        <rect y="660" width="1024" height="364" fill="#0b4a3d" />
        <path d="M298 660 A214 214 0 0 0 726 660 Z" fill="url(#logo-refl)" />
        <path d="M298 660 A214 214 0 0 1 726 660 Z" fill="url(#logo-sun)" />
        <path fill="#f6efe2" fillRule="evenodd" d="M-20 520 Q512 250 1044 520 V660 H726 A214 214 0 0 0 298 660 H-20 Z" />
        <path d="M-20 520 Q512 250 1044 520" fill="none" stroke="#fffbf3" strokeWidth="44" strokeLinecap="round" />
        <path d="M490 446 H534 L540 398 H484 Z" fill="#f2b544" />
      </g>
    </svg>
  );
}
