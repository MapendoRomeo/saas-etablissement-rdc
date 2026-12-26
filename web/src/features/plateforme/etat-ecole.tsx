"use client";

/** Ouvrir, suspendre, rétablir ou archiver une école, avec un motif (FR-SAAS-004). */

import * as React from "react";
import { Archive, CirclePause, CirclePlay } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampZoneTexte,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import type { ActionMenu } from "@/components/patterns/menu-actions";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { motifRequis } from "@/features/abonnements/fiche-abonnement";
import { CHEMIN_ECOLES, type FicheEcole } from "@/features/plateforme/donnees";
import { ROUTE_BFF_TENANTS, type TransitionTenant } from "@/lib/api/plateforme";
import { useEcriture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";

type Changement = {
  titre: string;
  bouton: string;
  consequence: string;
  succes: string;
  /** L'avis que reçoit la direction donne le motif. */
  motifEnvoye?: true;
};

const CHANGEMENTS: Record<TransitionTenant, Changement> = {
  activate: {
    titre: "Ouvrir l'école",
    bouton: "Ouvrir l'école",
    consequence:
      "Ses membres peuvent se connecter et travailler. Sa direction en est prévenue si elle a déjà un compte.",
    succes: "École ouverte.",
  },
  suspend: {
    titre: "Suspendre l'école",
    bouton: "Suspendre l'école",
    consequence:
      "Tous ses utilisateurs sont déconnectés et ne peuvent plus entrer. Aucune donnée n'est supprimée, et son propriétaire peut encore en demander une copie.",
    succes: "École suspendue.",
    motifEnvoye: true,
  },
  reactivate: {
    titre: "Réactiver l'école",
    bouton: "Réactiver l'école",
    consequence:
      "L'école retrouve son accès. Un impayé encore dû ouvre un nouveau délai de grâce.",
    succes: "École réactivée.",
  },
  archive: {
    titre: "Archiver l'école",
    bouton: "Archiver l'école",
    consequence:
      "Cet état est définitif : l'école ne se rouvre plus. Ses données sont conservées, sans modification possible, et son propriétaire peut encore en demander une copie.",
    succes: "École archivée.",
    motifEnvoye: true,
  },
};

/** Ce que l'état d'une école permet, dans l'ordre où l'on s'en sert. */
export function changementsPossibles(statut: string): TransitionTenant[] {
  switch (statut) {
    case "configuration":
      return ["activate", "archive"];
    case "active":
      return ["suspend", "archive"];
    case "suspended":
      return ["reactivate", "archive"];
    default:
      return [];
  }
}

/** Celles que l'API vérifie pour chaque changement. */
const PERMISSIONS: Record<TransitionTenant, string> = {
  activate: "saas.tenant.approve",
  suspend: "saas.tenant.suspend",
  reactivate: "saas.tenant.suspend",
  archive: "saas.tenant.archive",
};

const ICONES = {
  activate: CirclePlay,
  suspend: CirclePause,
  reactivate: CirclePlay,
  archive: Archive,
};

const schema = z.object({ reason: motifRequis });

function FormulaireEtat({
  ecole,
  transition,
  surFin,
}: {
  ecole: Pick<FicheEcole, "id">;
  transition: TransitionTenant;
  surFin: () => void;
}) {
  const { bouton, consequence, succes, motifEnvoye } = CHANGEMENTS[transition];
  const formulaire = useFormulaire({ schema, valeurs: { reason: "" } });
  const changer = useEcriture<z.output<typeof schema>, { sessions_revoked: number }>({
    chemin: `${CHEMIN_ECOLES}/${ecole.id}/${transition}`,
    invalide: [
      CHEMIN_ECOLES,
      ROUTE_BFF_TENANTS,
      "/platform/subscriptions",
      "/platform/overview",
    ],
    succes: ({ sessions_revoked: fermees }) =>
      fermees > 0
        ? `${succes} ${fermees} ${fermees > 1 ? "sessions fermées" : "session fermée"}.`
        : succes,
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={changer.mutateAsync}>
      <p className="text-small text-texte-2">{consequence}</p>
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        lignes={3}
        aide={
          motifEnvoye
            ? "Envoyé à la direction et au comptable de l'école, et inscrit au journal."
            : "Inscrit au journal."
        }
      />
      <ActionsFormulaire libelle={bouton} surAnnulation={surFin} />
    </Formulaire>
  );
}

/** Les gestes sur l'état d'une école, à placer dans un menu, et leur feuille. */
export function useChangementEtat(ecole: Pick<FicheEcole, "id" | "name" | "status">) {
  const { peut } = usePermissions();
  const [transition, setTransition] = React.useState<TransitionTenant | null>(null);
  const actions: ActionMenu[] = changementsPossibles(ecole.status)
    .filter((possible) => peut(PERMISSIONS[possible]))
    .map((possible) => ({
      libelle: CHANGEMENTS[possible].bouton,
      icone: ICONES[possible],
      destructive: possible === "suspend" || possible === "archive",
      surChoix: () => setTransition(possible),
    }));
  const fermer = () => setTransition(null);
  const feuille = (
    <Sheet open={transition !== null} onOpenChange={(ouvert) => !ouvert && fermer()}>
      <SheetContent
        titre={transition ? CHANGEMENTS[transition].titre : ""}
        description={ecole.name}
      >
        {transition ? (
          <FormulaireEtat ecole={ecole} transition={transition} surFin={fermer} />
        ) : null}
      </SheetContent>
    </Sheet>
  );
  return { actions, feuille };
}
