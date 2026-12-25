import type { ReactNode } from "react";
import { cn } from "@/lib/utils";

export type AvancementProps = {
  fait: number;
  total: number;
  /** Lu à la place du dessin, ex. « 18 appels validés sur 24 ». */
  libelle: string;
  className?: string;
};

const partDe = (fait: number, total: number) =>
  total > 0 ? Math.min(1, Math.max(0, fait / total)) : 0;

/** Barre : le fait est plein, le reste est hachuré. Prend la couleur du texte. */
export function Avancement({ fait, total, libelle, className }: AvancementProps) {
  const part = partDe(fait, total);
  return (
    <div
      role="img"
      aria-label={libelle}
      className={cn("flex h-3 w-full gap-0.5 overflow-hidden rounded-full", className)}
    >
      {part > 0 ? (
        <span
          className="origin-left animate-avance rounded-full bg-current"
          style={{ width: `${part * 100}%`, minWidth: 12 }}
        />
      ) : null}
      {part < 1 ? (
        <span className="hachure flex-1 rounded-full opacity-45" />
      ) : null}
    </div>
  );
}

/**
 * Anneau : la même lecture en rond, avec une valeur au centre. À réserver à un
 * seul chiffre par écran.
 */
export function Anneau({
  fait,
  total,
  libelle,
  children,
  className,
}: AvancementProps & { children?: ReactNode }) {
  const part = partDe(fait, total);
  const rayon = 42;
  const tour = 2 * Math.PI * rayon;
  return (
    <div className={cn("relative size-36", className)}>
      <svg viewBox="0 0 100 100" role="img" aria-label={libelle} className="size-full -rotate-90">
        <circle
          cx="50"
          cy="50"
          r={rayon}
          fill="none"
          stroke="currentColor"
          strokeWidth="13"
          strokeDasharray="1.4 3.2"
          className="opacity-35"
        />
        <circle
          cx="50"
          cy="50"
          r={rayon}
          fill="none"
          stroke="currentColor"
          strokeWidth="13"
          strokeLinecap="round"
          strokeDasharray={`${tour * part} ${tour}`}
          className="transition-[stroke-dasharray] duration-700 ease-out"
        />
      </svg>
      <div className="absolute inset-0 flex flex-col items-center justify-center text-center">
        {children}
      </div>
    </div>
  );
}

/**
 * Registre : une case par élément, comme dans le registre d'appel. Pleine quand
 * c'est fait, hachurée quand il reste à faire. Au-delà de 60, une barre.
 */
export function Registre({ fait, total, libelle, className }: AvancementProps) {
  if (total > 60) {
    return <Avancement {...{ fait, total, libelle, className }} />;
  }
  return (
    <div role="img" aria-label={libelle} className={cn("flex flex-wrap gap-1", className)}>
      {Array.from({ length: total }, (_, rang) => (
        <span
          key={rang}
          className={cn(
            "size-3.5 rounded-[4px]",
            rang < fait ? "bg-current" : "hachure opacity-45",
          )}
        />
      ))}
    </div>
  );
}
