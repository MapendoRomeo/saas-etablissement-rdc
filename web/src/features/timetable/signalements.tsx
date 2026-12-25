import { Alerte } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import type { Anomalie, Conflit } from "./types";

/** Phrase au singulier ou au pluriel : « 2 conflits ». */
export function compter(n: number, singulier: string, pluriel: string): string {
  return `${n} ${n > 1 ? pluriel : singulier}`;
}

/**
 * Conflits et anomalies d'un emploi du temps, chacun expliqué et relié à sa
 * case. Ce qui empêche de publier vient d'abord.
 */
export function Signalements({
  conflits,
  anomalies,
  surVoir,
  creneauDuCours,
}: {
  conflits: readonly Conflit[];
  anomalies: readonly Anomalie[];
  /** Montre la case concernée ; absent dans un récapitulatif. */
  surVoir?: (creneau: string) => void;
  creneauDuCours?: (cours: string) => string | undefined;
}) {
  const bloquants = conflits.filter((c) => c.blocking);
  const signales = conflits.filter((c) => !c.blocking);
  const total = bloquants.length + anomalies.length;
  const voir = (creneau: string | undefined) =>
    surVoir && creneau ? (
      <Button
        variant="link"
        size="sm"
        className="h-auto min-h-0 px-0 align-baseline md:min-h-0"
        onClick={() => surVoir(creneau)}
      >
        Voir la case
      </Button>
    ) : null;
  return (
    <>
      {total > 0 ? (
        <Alerte
          ton="danger"
          titre={`${compter(total, "point est à régler", "points sont à régler")} avant de publier.`}
          className="sans-impression"
        >
          <ul className="flex flex-col gap-1">
            {bloquants.map((conflit) => (
              <li key={`${conflit.type}-${conflit.entry_id}-${conflit.message}`}>
                {conflit.message} {voir(conflit.slot_id)}
              </li>
            ))}
            {anomalies.map((anomalie) => (
              <li key={`${anomalie.code}-${anomalie.message}`}>
                {anomalie.message}{" "}
                {voir(creneauDuCours?.(anomalie.entry_ids[0] ?? ""))}
              </li>
            ))}
          </ul>
        </Alerte>
      ) : null}
      {signales.length > 0 ? (
        <Alerte
          ton="attention"
          titre={`${compter(signales.length, "cours est aussi prévu", "cours sont aussi prévus")} dans un autre brouillon.`}
          className="sans-impression"
        >
          <p>La première classe publiée gardera la place.</p>
          <ul className="mt-1 flex flex-col gap-1">
            {signales.map((conflit) => (
              <li key={`${conflit.type}-${conflit.entry_id}-${conflit.message}`}>
                {conflit.message} {voir(conflit.slot_id)}
              </li>
            ))}
          </ul>
        </Alerte>
      ) : null}
    </>
  );
}
