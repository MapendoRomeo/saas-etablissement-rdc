import { cn } from "@/lib/utils";

/**
 * Squelette de chargement de cartes ou d'indicateurs (guide frontend § B.12) :
 * annonce le chargement (`role="status"` + libellé masqué) et respecte
 * `prefers-reduced-motion`.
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
      className={cn("grid gap-4 sm:grid-cols-2 lg:grid-cols-3", className)}
    >
      <span className="sr-only">{label}</span>
      {Array.from({ length: count }).map((_, index) => (
        <div
          key={index}
          aria-hidden="true"
          className="flex flex-col gap-3 rounded-lg border border-neutral-200 bg-surface p-6"
        >
          <div className="h-4 w-1/2 animate-pulse rounded-sm bg-neutral-200 motion-reduce:animate-none" />
          <div className="h-8 w-2/3 animate-pulse rounded-sm bg-neutral-100 motion-reduce:animate-none" />
          <div className="h-4 w-full animate-pulse rounded-sm bg-neutral-100 motion-reduce:animate-none" />
        </div>
      ))}
    </div>
  );
}
