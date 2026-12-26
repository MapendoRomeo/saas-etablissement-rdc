import { Checkbox } from "@/components/ui/checkbox";
import { JOURS } from "./semaine";

/** Cases à cocher des jours de la semaine. */
export function ChoixJours({
  id,
  jours,
  exclus = [],
  surChangement,
  "aria-label": libelle,
  "aria-describedby": description,
  "aria-invalid": invalide,
}: {
  id: string;
  jours: readonly number[];
  /** Jours absents du choix (celui qu'on recopie). */
  exclus?: readonly number[];
  surChangement: (jours: number[]) => void;
  "aria-label": string;
  "aria-describedby"?: string;
  "aria-invalid"?: true;
}) {
  return (
    <div
      id={id}
      role="group"
      aria-label={libelle}
      aria-describedby={description}
      className="grid grid-cols-2 gap-x-4 gap-y-3 sm:grid-cols-3"
    >
      {JOURS.filter(({ numero }) => !exclus.includes(numero)).map(
        ({ numero, nom }) => {
          const idJour = `${id}-${numero}`;
          return (
            <div key={numero} className="flex items-center gap-2">
              <Checkbox
                id={idJour}
                checked={jours.includes(numero)}
                aria-invalid={invalide}
                onCheckedChange={(coche) =>
                  surChangement(
                    coche === true
                      ? [...jours, numero].sort((a, b) => a - b)
                      : jours.filter((jour) => jour !== numero),
                  )
                }
              />
              <label htmlFor={idJour} className="text-small">
                {nom}
              </label>
            </div>
          );
        },
      )}
    </div>
  );
}
