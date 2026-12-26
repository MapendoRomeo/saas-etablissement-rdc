"use client";

import * as React from "react";
import { AlerteErreur } from "@/components/patterns/alerte";
import { ChoixSegmente } from "@/components/patterns/choix-segmente";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { ROUTE_BFF_ROLES } from "@/lib/api/roles";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";

const CHEMIN = "/tenant/ownership";

const STATUTS = [
  { valeur: "private", libelle: "Privée" },
  { valeur: "subsidized", libelle: "Conventionnée" },
  { valeur: "public", libelle: "Publique" },
];

/**
 * Ce qu'est l'école : privée, conventionnée ou publique (FR-IAM-007, PRD § 9.2). C'est ce
 * qui permet, ou non, de donner le rôle de promoteur.
 */
export function StatutEcole() {
  const { peut } = usePermissions();
  const lecture = useLecture<{ ownership: string | null }>(
    peut("tenant.settings.read") ? CHEMIN : null,
  );
  const actuel = lecture.data?.ownership ?? null;
  const [choix, setChoix] = React.useState<string | null>(null);
  const enregistrer = useEcriture<string>({
    methode: "PUT",
    chemin: CHEMIN,
    corps: (ownership) => ({ ownership, previous: actuel }),
    invalide: [CHEMIN, ROUTE_BFF_ROLES],
    succes: "Statut de l'école enregistré.",
    apresSucces: () => setChoix(null),
  });
  if (!peut("tenant.settings.read")) return null;

  const change = choix !== null && choix !== actuel;
  const conflit = enregistrer.error?.code === "VERSION_CONFLICT";
  return (
    <SectionPage
      titre="Statut de l'école"
      aide="Le rôle de promoteur ne se donne que dans une école privée. Qui l'a déjà le garde."
    >
      <EtatLecture
        lecture={lecture}
        titreErreur="Le statut de l'école n'a pas pu être chargé."
        chargement={
          <SkeletonTable rows={1} columns={1} label="Chargement du statut…" />
        }
      >
        {({ ownership }) =>
          peut("tenant.settings.update") ? (
            <div className="flex flex-col items-start gap-4">
              <ChoixSegmente
                libelle="Statut de l'école"
                segments={STATUTS}
                valeur={choix ?? ownership}
                desactive={enregistrer.isPending}
                surChangement={(valeur) => {
                  enregistrer.reset();
                  setChoix(valeur);
                }}
              />
              {enregistrer.error ? (
                <AlerteErreur
                  titre={
                    conflit
                      ? "Quelqu'un vient de changer ce statut."
                      : enregistrer.error.message
                  }
                  requestId={
                    conflit ? undefined : enregistrer.error.requestId
                  }
                  action={
                    conflit ? (
                      <Button
                        type="button"
                        variant="secondary"
                        size="sm"
                        onClick={() => {
                          enregistrer.reset();
                          setChoix(null);
                          void lecture.refetch();
                        }}
                      >
                        Voir le statut actuel
                      </Button>
                    ) : null
                  }
                />
              ) : null}
              {change ? (
                <Button
                  type="button"
                  loading={enregistrer.isPending}
                  loadingText="Enregistrement…"
                  onClick={() => enregistrer.mutate(choix)}
                >
                  Enregistrer le statut
                </Button>
              ) : null}
            </div>
          ) : (
            <p className="text-small text-texte-2">
              {STATUTS.find(({ valeur }) => valeur === ownership)?.libelle ??
                "Pas encore renseigné"}
            </p>
          )
        }
      </EtatLecture>
    </SectionPage>
  );
}
