import { Mail } from "lucide-react";
import { Statut } from "@/components/patterns/status-badge";
import type { Compte } from "@/features/eleves/types";
import { formatDate } from "@/lib/format";

/** « Accès actif », « Invitation envoyée… » ou « Sans accès ». */
export function EtatCompte({ compte }: { compte: Compte }) {
  if (compte.status === "active") return <Statut>Accès actif</Statut>;
  if (compte.status === "invited") {
    return (
      <Statut ton="info" icone={Mail}>
        Invitation envoyée
        {compte.expires_at
          ? `, valable jusqu'au ${formatDate(compte.expires_at)}`
          : ""}
      </Statut>
    );
  }
  return <Statut>Sans accès</Statut>;
}
