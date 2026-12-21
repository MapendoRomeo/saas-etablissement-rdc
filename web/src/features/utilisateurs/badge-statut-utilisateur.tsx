import type { LucideIcon } from "lucide-react";
import { Archive, CircleCheck, CircleSlash, Clock } from "lucide-react";
import {
  StatusBadge,
  type StatusTone,
} from "@/components/patterns/status-badge";
import type { StatutUtilisateur } from "@/lib/api/utilisateurs";

/**
 * Badge de statut d'un membre (US-03-05, UX-IAM-01/03) : icône + libellé +
 * ton — la couleur ne porte jamais le sens seule (UX-04).
 */
const CONFIG: Record<
  StatutUtilisateur,
  { libelle: string; tone: StatusTone; icon: LucideIcon }
> = {
  active: { libelle: "Actif", tone: "success", icon: CircleCheck },
  invited: { libelle: "Invité", tone: "warning", icon: Clock },
  suspended: { libelle: "Désactivé", tone: "neutral", icon: CircleSlash },
  archived: { libelle: "Archivé", tone: "neutral", icon: Archive },
};

export function BadgeStatutUtilisateur({
  statut,
}: {
  statut: StatutUtilisateur;
}) {
  const config = CONFIG[statut];
  return (
    <StatusBadge tone={config.tone} icon={config.icon}>
      {config.libelle}
    </StatusBadge>
  );
}
