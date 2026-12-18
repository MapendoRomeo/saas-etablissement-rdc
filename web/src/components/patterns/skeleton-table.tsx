import { cn } from "@/lib/utils";

/**
 * Squelette de chargement d'un tableau (guide frontend § B.12) :
 * annonce le chargement aux lecteurs d'écran (`role="status"` + libellé
 * masqué), conserve la hauteur des lignes pour éviter tout saut de mise en page.
 */
export type SkeletonTableProps = {
  rows?: number;
  columns?: number;
  label?: string;
  className?: string;
};

export function SkeletonTable({
  rows = 5,
  columns = 4,
  label = "Chargement du tableau…",
  className,
}: SkeletonTableProps) {
  return (
    <div
      role="status"
      aria-live="polite"
      aria-busy="true"
      data-slot="skeleton-table"
      className={cn(
        "w-full overflow-hidden rounded-lg border border-neutral-200 bg-surface",
        className,
      )}
    >
      <span className="sr-only">{label}</span>
      <div aria-hidden="true" className="flex flex-col">
        <div className="flex items-center gap-4 border-b border-neutral-200 bg-neutral-100 px-4 py-3">
          {Array.from({ length: columns }).map((_, index) => (
            <div
              key={index}
              className="h-4 flex-1 rounded-sm bg-neutral-200"
            />
          ))}
        </div>
        {Array.from({ length: rows }).map((_, rowIndex) => (
          <div
            key={rowIndex}
            className="flex items-center gap-4 border-b border-neutral-200 px-4 py-3.5 last:border-b-0"
          >
            {Array.from({ length: columns }).map((_, columnIndex) => (
              <div
                key={columnIndex}
                className="h-4 flex-1 animate-pulse rounded-sm bg-neutral-100 motion-reduce:animate-none"
              />
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}
