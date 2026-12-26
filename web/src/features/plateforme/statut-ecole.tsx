import { Archive, CirclePause, Clock, type LucideIcon } from "lucide-react";
import { Statut, type StatusTone } from "@/components/patterns/status-badge";
import { libelleStatutTenant } from "@/features/plateforme/messages-plateforme";

/** Une école active s'écrit simplement ; le reste se signale. */
const SIGNAUX: Record<string, { ton: StatusTone; icone: LucideIcon }> = {
  configuration: { ton: "info", icone: Clock },
  pending: { ton: "info", icone: Clock },
  past_due: { ton: "warning", icone: Clock },
  suspended: { ton: "danger", icone: CirclePause },
  archived: { ton: "neutral", icone: Archive },
};

export function StatutEcole({ statut }: { statut: string }) {
  const signal = SIGNAUX[statut];
  return (
    <Statut ton={signal?.ton} icone={signal?.icone}>
      {libelleStatutTenant(statut)}
    </Statut>
  );
}
