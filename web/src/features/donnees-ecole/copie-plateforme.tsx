"use client";

/**
 * Côté plateforme : lancer la copie des données d'une école à sa demande écrite, et voir
 * où elle en est (BR-SBS-05). Elle est remise au propriétaire ; rien ici ne l'ouvre.
 */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampCase,
  ChampZoneTexte,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import {
  enPreparation,
  type StatutCopie,
  type SuiviCopie,
} from "@/features/donnees-ecole/types";
import { CHEMIN_ECOLES, type FicheEcole } from "@/features/plateforme/donnees";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate, formatDateHeure } from "@/lib/format";
import { usePermissions } from "@/lib/session";

type SuiviPlateforme = {
  owners: number;
  available: boolean;
  limit: number;
  items: SuiviCopie[];
};

const RELECTURE_MS = 10_000;

const ETATS: Record<StatutCopie, string> = {
  queued: "En préparation",
  running: "En préparation",
  completed: "Prête",
  failed: "Échec",
  expired: "Effacée",
};

const schema = z.object({
  documents: z.boolean(),
  reason: z
    .string()
    .trim()
    .min(10, "Dites qui l'a demandée et comment (10 caractères au moins).")
    .max(500, "500 caractères au plus."),
});

type Saisie = z.output<typeof schema>;

function FormulaireCopie({ chemin, surFin }: { chemin: string; surFin: () => void }) {
  const formulaire = useFormulaire({
    schema,
    valeurs: { documents: true, reason: "" },
  });
  const lancer = useEcriture<Saisie, { id: string }>({
    chemin,
    invalide: [chemin],
    succes: "Préparation lancée. Le propriétaire de l'école sera prévenu par e-mail.",
    apresSucces: surFin,
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "support.data_export",
    "Vous lancez la copie de toutes les données d'une école : confirmez votre identité.",
  );
  return (
    <>
      <Formulaire
        formulaire={formulaire}
        surEnvoi={(saisie) => executer(() => lancer.mutateAsync(saisie))}
      >
        <p className="text-small text-texte-2">
          La copie est remise au propriétaire de l&apos;école, par un lien réservé à son
          compte. Vous ne la recevez pas et ne pouvez pas l&apos;ouvrir.
        </p>
        <ChampZoneTexte
          nom="reason"
          libelle="Demande reçue"
          lignes={3}
          aide="Qui l'a faite, quand et comment. Inscrit au journal de l'école."
        />
        <ChampCase nom="documents" libelle="Joindre les documents déposés et les photos" />
        <ActionsFormulaire
          libelle="Lancer la copie"
          libelleEnCours="Envoi…"
          surAnnulation={surFin}
        />
      </Formulaire>
      {dialogue}
    </>
  );
}

export function CopiePlateforme({ ecole }: { ecole: Pick<FicheEcole, "id" | "name"> }) {
  const chemin = `${CHEMIN_ECOLES}/${ecole.id}/data-exports`;
  const { peut } = usePermissions();
  const [ouvert, setOuvert] = React.useState(false);
  const [attendue, setAttendue] = React.useState(false);
  const lecture = useLecture<SuiviPlateforme>(chemin, {
    intervalle: attendue ? RELECTURE_MS : false,
  });
  const enCours = lecture.data?.items.some(enPreparation) ?? false;
  if (enCours !== attendue) setAttendue(enCours);
  const suivi = lecture.data;
  const possible =
    peut("saas.tenant.archive") && suivi?.available && suivi.owners > 0 && !enCours;
  return (
    <SectionPage
      titre="Copie de ses données"
      aide="Les données d'une école lui appartiennent, même suspendue ou archivée."
      actions={
        possible ? (
          <Button variant="secondary" onClick={() => setOuvert(true)}>
            Lancer une copie
          </Button>
        ) : null
      }
    >
      <EtatLecture lecture={lecture} titreErreur="Les copies n'ont pas pu être lues.">
        {({ owners, available, items, limit }) => (
          <>
            {available ? null : (
              <p className="text-small text-texte-2">
                Le stockage des fichiers n&apos;est pas configuré : aucune copie ne peut
                être préparée.
              </p>
            )}
            {owners === 0 ? (
              <p className="text-small text-texte-2">
                Cette école n&apos;a pas de propriétaire actif : personne ne pourrait
                recevoir la copie.
              </p>
            ) : null}
            {items.length === 0 ? (
              <p className="text-small text-texte-2">
                Aucune copie n&apos;a été demandée.
              </p>
            ) : (
              <Tableau
                legende="Copies des données de l'école"
                lignes={items}
                cle={(copie) => copie.id}
                colonnes={[
                  {
                    cle: "demande",
                    titre: "Demandée le",
                    rendu: (copie) => formatDateHeure(copie.requested_at),
                  },
                  {
                    cle: "origine",
                    titre: "Lancée par",
                    mobile: "precision",
                    rendu: (copie) =>
                      copie.origin === "platform" ? "La plateforme" : "Son propriétaire",
                  },
                  {
                    cle: "etat",
                    titre: "État",
                    mobile: "valeur",
                    rendu: (copie) => ETATS[copie.status],
                  },
                  {
                    cle: "remise",
                    titre: "Remise",
                    rendu: (copie) => {
                      if (copie.downloaded) return "Téléchargée par l'école";
                      return copie.status === "completed" && copie.expires_at
                        ? `À prendre avant le ${formatDate(copie.expires_at)}`
                        : "—";
                    },
                  },
                ]}
              />
            )}
            {items.length >= limit ? (
              <p className="text-caption text-texte-2">Les {limit} plus récentes.</p>
            ) : null}
          </>
        )}
      </EtatLecture>
      <Sheet open={ouvert} onOpenChange={setOuvert}>
        <SheetContent titre="Lancer une copie" description={ecole.name}>
          <FormulaireCopie chemin={chemin} surFin={() => setOuvert(false)} />
        </SheetContent>
      </Sheet>
    </SectionPage>
  );
}
