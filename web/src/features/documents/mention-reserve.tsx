import { Lock } from "lucide-react";
import type { DocumentRecu } from "./types";

/**
 * Cadenas d'un document réservé (FR-DOC-004). Une pièce d'identité partagée avec la
 * famille avant cette règle l'est aussi : l'équipe ne la lit pas.
 */
export function MentionReserve({
  document: { access_level: niveau, sensitive: sensible },
}: {
  document: Pick<DocumentRecu, "access_level" | "sensitive">;
}) {
  if (niveau !== "restricted" && !sensible) return null;
  return (
    <span className="inline-flex items-center gap-1 text-caption font-semibold whitespace-nowrap text-texte-2">
      <Lock aria-hidden="true" strokeWidth={2} className="size-3.5" />
      Réservé
    </span>
  );
}
