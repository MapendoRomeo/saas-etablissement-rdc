import { cn } from "@/lib/utils";

/**
 * Squelette de tuiles (guide frontend § B.12) : annonce le chargement
 * (`role="status"` + libellé masqué), sans animation.
 */
export type SkeletonCardsProps = {
  count?: number;
  label?: string;
  className?: string;
};

export function SkeletonCards({
  count = 3,
  label = "Chargement…",
  className,
}: SkeletonCardsProps) {
  return (
    <div
      role="status"
      aria-live="polite"
      aria-busy="true"
      data-slot="skeleton-cards"
      className={cn(
        "differe grid gap-3 sm:grid-cols-[repeat(auto-fit,minmax(min(100%,13.5rem),1fr))]",
        className,
      )}
    >
      <span className="sr-only">{label}</span>
      {Array.from({ length: count }).map((_, index) => (
        <div
          key={index}
          aria-hidden="true"
          className="flex min-h-32 flex-col gap-3 rounded-xl bg-structure p-5"
        >
          <div className="h-3.5 w-1/2 rounded-full bg-survol" />
          <div className="mt-auto h-8 w-2/3 rounded-full bg-survol" />
          <div className="h-3 w-1/3 rounded-full bg-survol" />
        </div>
      ))}
    </div>
  );
}
