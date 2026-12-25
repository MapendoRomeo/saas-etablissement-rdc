import { Check } from "lucide-react";
import { cn } from "@/lib/utils";

export type Etape = { cle: string; libelle: string };

/**
 * Progression d'un parcours : une étape faite est pleine, celle en cours est à
 * l'encre, le reste est hachuré. Au téléphone, seule l'étape en cours garde son
 * libellé.
 */
export function Etapes({
  etapes,
  courante,
  libelle = "Étapes",
  className,
}: {
  etapes: readonly Etape[];
  courante: string;
  libelle?: string;
  className?: string;
}) {
  const position = etapes.findIndex((etape) => etape.cle === courante);
  return (
    <nav aria-label={libelle} className={className}>
      <ol className="flex gap-1.5 md:gap-2">
        {etapes.map((etape, index) => {
          const faite = index < position;
          const active = index === position;
          return (
            <li
              key={etape.cle}
              aria-current={active ? "step" : undefined}
              className={cn(
                "flex min-w-0 flex-1 flex-col gap-2 text-small",
                active && "max-md:flex-3",
              )}
            >
              <span
                aria-hidden="true"
                className={cn(
                  "h-2.5 rounded-full",
                  faite
                    ? "bg-bouton"
                    : active
                      ? "bg-encre"
                      : "hachure text-texte-3/60",
                )}
              />
              <span
                className={cn(
                  "flex items-start gap-1.5",
                  active
                    ? "font-semibold text-texte-1"
                    : "text-texte-2 max-md:sr-only",
                )}
              >
                {faite ? (
                  <Check
                    aria-hidden="true"
                    strokeWidth={2.5}
                    className="mt-0.75 size-3.5 shrink-0 text-action"
                  />
                ) : null}
                <span className="min-w-0">
                  {etape.libelle}
                  {faite ? <span className="sr-only"> (terminée)</span> : null}
                </span>
              </span>
            </li>
          );
        })}
      </ol>
    </nav>
  );
}
