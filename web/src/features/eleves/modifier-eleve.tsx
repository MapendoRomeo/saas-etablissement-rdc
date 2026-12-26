"use client";

import * as React from "react";
import { useRouter } from "next/navigation";
import type { z } from "zod";
import {
  ActionsFormulaire,
  ChampDate,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { useAvertissementSortie } from "@/components/patterns/barre-actions";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { AccesRefuse } from "@/components/shell/acces-refuse";
import {
  ChampsComplementsEleve,
  ChampsIdentiteEleve,
} from "@/features/eleves/champs-eleve";
import { DialogueDoublons } from "@/features/eleves/dialogue-doublons";
import { RechargerVersion } from "@/features/eleves/dialogues-tuteur";
import { LECTURES_ELEVES } from "@/features/eleves/donnees";
import {
  schemaModificationEleve,
  valeursEleve,
} from "@/features/eleves/schemas";
import type { DoublonsProbables, Eleve } from "@/features/eleves/types";
import { ErreurApi, useEcriture, useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";
import { aujourdhui } from "@/lib/format";

export function ModifierEleve({ id }: { id: string }) {
  const { peut } = usePermissions();
  return peut("student.update") ? <Modification id={id} /> : <AccesRefuse />;
}

function Modification({ id }: { id: string }) {
  const lecture = useLecture<Eleve>(`/students/${id}`, { fraicheur: 0 });
  const nom = lecture.data?.display_name;
  return (
    <CorpsPage largeur="formulaire">
      <EntetePage
        titre={nom ? `Modifier ${nom}` : "Modifier l'élève"}
        parent={{ href: `/eleves/${id}`, libelle: nom ?? "Fiche de l'élève" }}
      />
      <EtatLecture
        lecture={lecture}
        titreErreur="La fiche n'a pas pu être chargée."
      >
        {(eleve) =>
          eleve.status === "archived" ? (
            <Alerte titre="Cette fiche est archivée.">
              Restaurez-la avant de la modifier.
            </Alerte>
          ) : (
            <FormulaireEleve
              key={eleve.version}
              eleve={eleve}
              surRechargement={() => void lecture.refetch()}
            />
          )
        }
      </EtatLecture>
    </CorpsPage>
  );
}

function FormulaireEleve({
  eleve,
  surRechargement,
}: {
  eleve: Eleve;
  surRechargement: () => void;
}) {
  const router = useRouter();
  const formulaire = useFormulaire({
    schema: schemaModificationEleve,
    valeurs: valeursEleve(eleve),
  });
  const retour = () => router.push(`/eleves/${eleve.id}`);
  // Un nom corrigé peut révéler une autre fiche du même élève : la question se
  // pose une fois, à l'enregistrement.
  const [doublons, setDoublons] = React.useState<DoublonsProbables | null>(
    null,
  );
  const accord = React.useRef(false);
  const refFormulaire = React.useRef<HTMLFormElement>(null);
  const enregistrer = useEcriture<
    z.output<typeof schemaModificationEleve> & { confirm_duplicate?: boolean },
    Eleve
  >({
    methode: "PUT",
    chemin: `/students/${eleve.id}`,
    corps: (saisie) => ({ ...saisie, version: eleve.version }),
    invalide: LECTURES_ELEVES,
    succes: "Fiche enregistrée.",
    apresSucces: retour,
  });
  useAvertissementSortie(
    formulaire.formState.isDirty && !enregistrer.isSuccess,
  );
  async function envoyer(saisie: z.output<typeof schemaModificationEleve>) {
    const confirmee = accord.current ? { confirm_duplicate: true } : {};
    accord.current = false;
    try {
      await enregistrer.mutateAsync({ ...saisie, ...confirmee });
    } catch (erreur) {
      if (erreur instanceof ErreurApi && erreur.code === "POSSIBLE_DUPLICATE") {
        setDoublons(erreur.data as DoublonsProbables);
        return;
      }
      throw erreur;
    }
  }
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={envoyer}
      ref={refFormulaire}
      className="gap-8"
    >
      {enregistrer.error?.code === "VERSION_CONFLICT" ? (
        <RechargerVersion surRechargement={surRechargement} />
      ) : null}
      <SectionPage titre="Identité" className="gap-4">
        <ChampsIdentiteEleve />
      </SectionPage>
      <SectionPage titre="Dossier" className="gap-4">
        <ChampsComplementsEleve>
          <RangeeChamps>
            <ChampTexte
              nom="matricule"
              libelle="Matricule"
              aide="À ne changer qu'en cas d'erreur : il figure sur les documents déjà remis."
            />
            <ChampDate
              nom="admission_date"
              libelle="Date d'admission"
              max={aujourdhui()}
            />
          </RangeeChamps>
        </ChampsComplementsEleve>
      </SectionPage>
      <ActionsFormulaire
        libelle="Enregistrer la fiche"
        surAnnulation={retour}
      />
      <DialogueDoublons
        doublons={doublons}
        consigne="Une autre fiche lui ressemble. Vérifiez qu'il ne s'agit pas du même élève."
        libelleConfirmation="Enregistrer quand même"
        surAnnulation={() => setDoublons(null)}
        surConfirmation={() => {
          setDoublons(null);
          accord.current = true;
          refFormulaire.current?.requestSubmit();
        }}
      />
    </Formulaire>
  );
}
