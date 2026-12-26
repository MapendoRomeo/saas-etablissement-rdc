"use client";

/**
 * « Comptée » et « visible des familles » sont deux choses (FR-EXM-003) : masquer une
 * évaluation publiée la retire aux familles, jamais du bulletin.
 */

import * as React from "react";
import { CircleCheck, EyeOff } from "lucide-react";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { StatusBadge, Statut } from "@/components/patterns/status-badge";
import type { Evaluation } from "@/features/assessment/types";
import { DialogueMotif } from "@/features/tenant/dialogue-motif";
import { useEcriture } from "@/lib/api/requetes";

export const MASQUEE = "Masquée aux familles";

/** État d'une évaluation publiée, dans une liste. */
export function StatutPubliee({ evaluation }: { evaluation: Evaluation }) {
  return evaluation.visible_to_families ? (
    <Statut ton="success" icone={CircleCheck}>
      Publiée
    </Statut>
  ) : (
    <Statut ton="warning" icone={EyeOff}>
      {MASQUEE}
    </Statut>
  );
}

/** Le même état, en tête de la page de l'évaluation. */
export function BadgePubliee({ evaluation }: { evaluation: Evaluation }) {
  return evaluation.visible_to_families ? (
    <StatusBadge tone="success" icon={CircleCheck}>
      Publiée
    </StatusBadge>
  ) : (
    <StatusBadge tone="warning" icon={EyeOff}>
      {MASQUEE}
    </StatusBadge>
  );
}

export type ChangementVisibilite = "masquer" | "montrer" | null;

/** Les deux gestes de la direction : masquer avec un motif, publier de nouveau. */
export function DialoguesVisibilite({
  evaluation,
  geste,
  surFermeture,
}: {
  evaluation: Evaluation;
  geste: ChangementVisibilite;
  surFermeture: () => void;
}) {
  const base = `/assessment/evaluations/${evaluation.id}`;
  const masquer = useEcriture<{ reason: string }, Evaluation>({
    chemin: `${base}/hide`,
    corps: ({ reason }) => ({ reason, version: evaluation.version }),
    invalide: ["/assessment"],
    succes: "Les familles ne voient plus ces notes.",
  });
  const montrer = useEcriture<void, Evaluation>({
    chemin: `${base}/show`,
    corps: () => ({ version: evaluation.version }),
    invalide: ["/assessment"],
    succes: "Notes publiées de nouveau. Les familles sont prévenues.",
    apresSucces: surFermeture,
  });
  return (
    <>
      <DialogueMotif
        ouvert={geste === "masquer"}
        demande={{
          titre: `Masquer « ${evaluation.title} » aux familles ?`,
          consequence:
            "Les élèves et leurs familles ne verront plus ces notes. Elles restent verrouillées et comptent toujours au bulletin.",
          action: "Masquer aux familles",
          confirmer: (reason) => masquer.mutateAsync({ reason }),
        }}
        surFermeture={surFermeture}
      />
      <ConfirmDialog
        open={geste === "montrer"}
        onOpenChange={(ouvert) => {
          if (ouvert) return;
          montrer.reset();
          surFermeture();
        }}
        title={`Publier de nouveau « ${evaluation.title} » ?`}
        description={
          <p>
            Les élèves et leurs familles verront ces notes et en seront
            prévenus.
          </p>
        }
        confirmLabel="Publier de nouveau"
        loading={montrer.isPending}
        loadingLabel="Publication…"
        error={montrer.error?.message}
        onConfirm={() => montrer.mutate()}
      />
    </>
  );
}
