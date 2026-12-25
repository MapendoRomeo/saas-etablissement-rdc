import type { LucideIcon } from "lucide-react";
import { Archive, CircleCheck, CircleSlash, Clock } from "lucide-react";
import {
  StatusBadge,
  Statut,
  type StatusTone,
} from "@/components/patterns/status-badge";
import type { StatutUtilisateur } from "@/lib/api/utilisateurs";

/**
 * Statut d'un membre (US-03-05, UX-IAM-01/03) : icône, mot et ton — la couleur
 * ne porte jamais le sens seule (UX-04).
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

/** Une fois par fiche, à côté du nom. */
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

/** Dans une liste : « Actif » s'écrit simplement, l'exception a son icône. */
export function StatutUtilisateurListe({
  statut,
}: {
  statut: StatutUtilisateur;
}) {
  const { libelle, tone, icon } = CONFIG[statut];
  return statut === "active" ? (
    <Statut>{libelle}</Statut>
  ) : (
    <Statut ton={tone} icone={icon}>
      {libelle}
    </Statut>
  );
}
