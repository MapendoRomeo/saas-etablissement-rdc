"use client";

/**
 * Données de santé (US-18-04) : masquées à l'ouverture, affichées sur demande.
 * Chaque affichage relit l'API, qui le consigne au journal d'audit ; rien ne
 * reste en cache après avoir quitté l'onglet.
 */

import * as React from "react";
import { useQueryClient } from "@tanstack/react-query";
import { z } from "zod";
import { LockKeyhole } from "lucide-react";
import {
  ActionsFormulaire,
  ChampCase,
  ChampChoix,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  RangeeChamps,
  choixOptionnel,
  texteOptionnel,
  useFormulaire,
} from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { EmptyState } from "@/components/patterns/empty-state";
import { ListeDefinitions, SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { RechargerVersion } from "@/features/eleves/dialogues-tuteur";
import { formatTelephone, lienTelephone } from "@/features/eleves/libelles";
import { telephoneOptionnel } from "@/features/eleves/schemas";
import type { Eleve, Sante } from "@/features/eleves/types";
import { cleLecture, useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate, formatDateHeure } from "@/lib/format";
import { usePermissions } from "@/lib/session";

const GROUPES = ["O+", "O-", "A+", "A-", "B+", "B-", "AB+", "AB-"];

export function OngletSante({ eleve }: { eleve: Eleve }) {
  const chemin = `/students/${eleve.id}/medical`;
  const { peut } = usePermissions();
  const client = useQueryClient();
  const [affiche, setAffiche] = React.useState(false);
  const [edition, setEdition] = React.useState(false);
  const lecture = useLecture<Sante>(affiche ? chemin : null, {
    fraicheur: Infinity,
  });
  const oublier = React.useCallback(
    () => client.removeQueries({ queryKey: cleLecture(chemin) }),
    [client, chemin],
  );
  React.useEffect(() => oublier, [oublier]);

  if (!affiche) {
    return (
      <EmptyState
        icon={LockKeyhole}
        title="Les données de santé sont masquées."
        description="Leur consultation est enregistrée à votre nom dans le journal d'audit."
        action={
          <Button variant="secondary" onClick={() => setAffiche(true)}>
            Afficher les données de santé
          </Button>
        }
      />
    );
  }
  const modifiable = peut("student.update") && eleve.status !== "archived";
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Les données de santé n'ont pas pu être chargées."
    >
      {(sante) => (
        <SectionPage
          titre="Santé"
          aide={
            sante.updated_at
              ? `Mis à jour le ${formatDateHeure(sante.updated_at)}${
                  sante.updated_by?.label ? ` par ${sante.updated_by.label}` : ""
                }.`
              : "Aucune information n'a encore été saisie."
          }
          actions={
            <>
              <Button
                variant="ghost"
                onClick={() => {
                  setAffiche(false);
                  oublier();
                }}
              >
                Masquer
              </Button>
              {modifiable ? (
                <Button variant="secondary" onClick={() => setEdition(true)}>
                  Modifier
                </Button>
              ) : null}
            </>
          }
        >
          <ListeDefinitions
            className="max-w-texte"
            elements={[
              { libelle: "Groupe sanguin", valeur: sante.blood_type },
              { libelle: "Allergies", valeur: sante.allergies },
              { libelle: "Maladies et traitements", valeur: sante.conditions },
              {
                libelle: "Contact d'urgence",
                valeur: sante.emergency_contact_name,
              },
              {
                libelle: "Téléphone d'urgence",
                valeur: sante.emergency_contact_phone ? (
                  <a
                    href={lienTelephone(sante.emergency_contact_phone)}
                    className="text-action tabular hover:underline"
                  >
                    {formatTelephone(sante.emergency_contact_phone)}
                  </a>
                ) : null,
              },
              {
                libelle: "Accord de la famille",
                valeur: sante.consent_at
                  ? `Recueilli le ${formatDate(sante.consent_at)}`
                  : "Non recueilli",
              },
            ]}
          />
          {edition ? (
            <Sheet open onOpenChange={setEdition}>
              <SheetContent
                titre="Modifier les données de santé"
                description={eleve.display_name}
              >
                <FormulaireSante
                  key={sante.version}
                  chemin={chemin}
                  sante={sante}
                  surFermeture={() => setEdition(false)}
                  surEnregistrement={(suivante) =>
                    client.setQueryData(cleLecture(chemin), suivante)
                  }
                  surRechargement={() => void lecture.refetch()}
                />
              </SheetContent>
            </Sheet>
          ) : null}
        </SectionPage>
      )}
    </EtatLecture>
  );
}

const schemaSante = z.object({
  blood_type: choixOptionnel(),
  allergies: texteOptionnel(2000),
  conditions: texteOptionnel(2000),
  emergency_contact_name: texteOptionnel(120),
  emergency_contact_phone: telephoneOptionnel(),
  consent: z.boolean(),
});

function FormulaireSante({
  chemin,
  sante,
  surFermeture,
  surEnregistrement,
  surRechargement,
}: {
  chemin: string;
  sante: Sante;
  surFermeture: () => void;
  surEnregistrement: (sante: Sante) => void;
  surRechargement: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaSante,
    valeurs: {
      blood_type: sante.blood_type ?? "",
      allergies: sante.allergies ?? "",
      conditions: sante.conditions ?? "",
      emergency_contact_name: sante.emergency_contact_name ?? "",
      emergency_contact_phone: sante.emergency_contact_phone ?? "",
      consent: sante.consent_at !== null,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaSante>, Sante>({
    methode: "PUT",
    chemin,
    corps: (saisie) => ({ ...saisie, version: sante.version }),
    succes: "Données de santé enregistrées.",
    apresSucces: (suivante) => {
      surEnregistrement(suivante);
      surFermeture();
    },
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      {enregistrer.error?.code === "VERSION_CONFLICT" ? (
        <RechargerVersion surRechargement={surRechargement} />
      ) : null}
      <ChampChoix
        nom="blood_type"
        libelle="Groupe sanguin"
        options={GROUPES.map((groupe) => ({ valeur: groupe, libelle: groupe }))}
        optionVide="Inconnu"
        invite="Inconnu"
        facultatif
      />
      <ChampZoneTexte
        nom="allergies"
        libelle="Allergies"
        lignes={3}
        facultatif
      />
      <ChampZoneTexte
        nom="conditions"
        libelle="Maladies et traitements"
        lignes={3}
        facultatif
      />
      <RangeeChamps>
        <ChampTexte
          nom="emergency_contact_name"
          libelle="Contact d'urgence"
          facultatif
        />
        <ChampTexte
          nom="emergency_contact_phone"
          libelle="Téléphone d'urgence"
          type="tel"
          inputMode="tel"
          facultatif
        />
      </RangeeChamps>
      <ChampCase
        nom="consent"
        libelle="La famille a donné son accord"
        aide="Accord recueilli pour conserver ces informations dans le dossier."
      />
      <ActionsFormulaire
        libelle="Enregistrer"
        surAnnulation={surFermeture}
      />
    </Formulaire>
  );
}
