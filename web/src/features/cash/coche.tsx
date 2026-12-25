/** Coche qui se trace une fois, quand l'argent est enregistré. */
export function CocheTracee() {
  return (
    <span
      aria-hidden="true"
      className="inline-flex size-16 shrink-0 animate-apparition items-center justify-center rounded-full bg-succes-fond text-succes"
    >
      <svg viewBox="0 0 32 32" fill="none" className="size-9">
        <path
          d="M7 17l6.2 6.2L25.5 10"
          pathLength={1}
          strokeDasharray={1}
          stroke="currentColor"
          strokeWidth={3.4}
          strokeLinecap="round"
          strokeLinejoin="round"
          className="animate-coche"
        />
      </svg>
    </span>
  );
}
