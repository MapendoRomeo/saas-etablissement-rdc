"use client";

/** Ajout d'un enseignant sans fiche d'employé (bénévole, intervenant). */

import * as React from "react";
import { useRouter } from "next/navigation";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampSegmente,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  choixRequis,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  useCreationSansDoublon,
  type ChoixIdentite,
} from "@/features/personnel/homonymes";
import { SEGMENTS_TYPE_ENSEIGNANT } from "@/features/personnel/libelles";
import type { Enseignant } from "@/features/personnel/types";
import { useEcriture } from "@/lib/api/requetes";

const schema = z.object({
  last_name: texteRequis("Indiquez le nom.", 100),
  middle_name: texteOptionnel(100),
  first_name: texteRequis("Indiquez le prénom.", 100),
  phone: texteOptionnel(30),
  teacher_type: choixRequis("Choisissez le niveau enseigné."),
  qualifications: texteOptionnel(1000),
});

type Saisie = z.output<typeof schema>;

function FormulaireEnseignant({ surFin }: { surFin: () => void }) {
  const router = useRouter();
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      last_name: "",
      middle_name: "",
      first_name: "",
      phone: "",
      teacher_type: "",
      qualifications: "",
    },
  });
  const creer = useEcriture<Saisie & ChoixIdentite, Enseignant>({
    chemin: "/staff/teachers",
    invalide: ["/staff"],
    succes: (enseignant) => `Enseignant enregistré : ${enseignant.display_name}.`,
    apresSucces: (enseignant) =>
      router.push(`/personnel/enseignants/${enseignant.id}`),
  });
  const { envoyer, dialogue } = useCreationSansDoublon<Saisie>(
    creer.mutateAsync,
  );

  return (
    <>
      <Formulaire formulaire={formulaire} surEnvoi={envoyer}>
        <ChampTexte nom="last_name" libelle="Nom" />
        <ChampTexte nom="middle_name" libelle="Post-nom" facultatif />
        <ChampTexte nom="first_name" libelle="Prénom" />
        <ChampTexte
          nom="phone"
          libelle="Téléphone"
          type="tel"
          inputMode="tel"
          facultatif
        />
        <ChampSegmente
          nom="teacher_type"
          libelle="Niveau enseigné"
          segments={SEGMENTS_TYPE_ENSEIGNANT}
        />
        <ChampZoneTexte
          nom="qualifications"
          libelle="Diplômes et qualifications"
          facultatif
          lignes={3}
        />
        <ActionsFormulaire
          libelle="Enregistrer l'enseignant"
          surAnnulation={surFin}
        />
      </Formulaire>
      {dialogue}
    </>
  );
}

export function AjoutEnseignant({
  ouvert,
  surFermeture,
}: {
  ouvert: boolean;
  surFermeture: () => void;
}) {
  return (
    <Sheet
      open={ouvert}
      onOpenChange={(suivant) => {
        if (!suivant) surFermeture();
      }}
    >
      <SheetContent
        titre="Ajouter un enseignant"
        description="Pour une personne que l'établissement ne rémunère pas. Un enseignant rémunéré s'ajoute depuis la liste des employés."
      >
        <FormulaireEnseignant surFin={surFermeture} />
      </SheetContent>
    </Sheet>
  );
}
