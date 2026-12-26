import { cn } from "@/lib/utils";

/**
 * Squelette d'un tableau (guide frontend § B.12) : annonce le chargement aux
 * lecteurs d'écran (`role="status"` + libellé masqué) et garde la hauteur des
 * lignes pour éviter tout saut. Les lignes s'estompent vers le bas : on ne sait
 * pas encore combien il y en aura.
 */
export type SkeletonTableProps = {
  rows?: number;
  columns?: number;
  label?: string;
  className?: string;
};

/* Des longueurs inégales, comme de vrais noms et montants. */
const LARGEURS = ["w-4/5", "w-3/5", "w-2/3", "w-1/2", "w-3/4"] as const;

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
      className={cn("differe w-full", className)}
    >
      <span className="sr-only">{label}</span>
      <div aria-hidden="true" className="flex flex-col">
        <div className="flex h-10 items-center gap-6">
          {Array.from({ length: columns }).map((_, index) => (
            // Sans `min-w-0`, six titres de 64 px élargissent l'écran d'un téléphone.
            <div key={index} className="min-w-0 flex-1">
              <div className="h-2.5 w-16 max-w-full rounded-full bg-survol" />
            </div>
          ))}
        </div>
        {Array.from({ length: rows }).map((_, rang) => (
          <div
            key={rang}
            style={{ opacity: Math.max(0.2, 1 - rang / (rows + 1)) }}
            className="flex h-13 items-center gap-6"
          >
            {Array.from({ length: columns }).map((_, colonne) => (
              <div key={colonne} className="flex-1">
                <div
                  className={cn(
                    "h-3.5 max-w-52 rounded-full bg-survol",
                    LARGEURS[(rang + colonne * 2) % LARGEURS.length],
                  )}
                />
              </div>
            ))}
          </div>
        ))}
      </div>
    </div>
  );
}
