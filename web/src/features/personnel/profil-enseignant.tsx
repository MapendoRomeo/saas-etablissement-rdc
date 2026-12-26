"use client";

/** Profil enseignant : niveau, code, qualifications, activité. */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampInterrupteur,
  ChampSegmente,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  choixRequis,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { ListeDefinitions, SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  SEGMENTS_TYPE_ENSEIGNANT,
  TYPES_ENSEIGNANT,
} from "@/features/personnel/libelles";
import type { Enseignant, TypeEnseignant } from "@/features/personnel/types";
import { useEcriture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";

export type Profil = {
  id: string;
  code: string;
  teacher_type: TypeEnseignant;
  qualifications: string | null;
  status: string;
  version: number;
};

function FormulaireProfil({
  profil,
  statutModifiable,
  surFin,
}: {
  profil: Profil;
  statutModifiable: boolean;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: z.object({
      teacher_type: choixRequis("Choisissez le niveau enseigné."),
      code: texteRequis("Indiquez un code.", 30),
      qualifications: texteOptionnel(1000),
      actif: z.boolean(),
    }),
    valeurs: {
      teacher_type: profil.teacher_type,
      code: profil.code,
      qualifications: profil.qualifications ?? "",
      actif: profil.status === "active",
    },
  });
  const enregistrer = useEcriture<
    {
      teacher_type: string;
      code: string;
      qualifications: string | null;
      actif: boolean;
    },
    Enseignant
  >({
    methode: "PUT",
    chemin: `/staff/teachers/${profil.id}`,
    corps: ({ actif, ...saisie }) => ({
      ...saisie,
      status: statutModifiable ? (actif ? "active" : "inactive") : undefined,
      version: profil.version,
    }),
    invalide: ["/staff"],
    succes: "Profil enseignant enregistré.",
    apresSucces: surFin,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={enregistrer.mutateAsync}
      correspondances={{ status: "actif" }}
    >
      <ChampSegmente
        nom="teacher_type"
        libelle="Niveau enseigné"
        segments={SEGMENTS_TYPE_ENSEIGNANT}
      />
      <ChampTexte nom="code" libelle="Code enseignant" />
      <ChampZoneTexte
        nom="qualifications"
        libelle="Diplômes et qualifications"
        lignes={3}
        facultatif
      />
      {statutModifiable ? (
        <ChampInterrupteur
          nom="actif"
          libelle="Peut recevoir des cours"
          aide="Un profil désactivé ne donne plus accès aux classes."
        />
      ) : null}
      <ActionsFormulaire
        libelle="Enregistrer le profil"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function AjoutProfil({
  employe,
  surFin,
}: {
  employe: string;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: z.object({
      teacher_type: choixRequis("Choisissez le niveau enseigné."),
      qualifications: texteOptionnel(1000),
    }),
    valeurs: { teacher_type: "", qualifications: "" },
  });
  const creer = useEcriture<
    { teacher_type: string; qualifications: string | null },
    Enseignant
  >({
    chemin: "/staff/teachers",
    corps: (saisie) => ({ ...saisie, employee_id: employe }),
    invalide: ["/staff"],
    succes: "Profil enseignant créé : des cours peuvent lui être confiés.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={creer.mutateAsync}>
      <ChampSegmente
        nom="teacher_type"
        libelle="Niveau enseigné"
        segments={SEGMENTS_TYPE_ENSEIGNANT}
      />
      <ChampZoneTexte
        nom="qualifications"
        libelle="Diplômes et qualifications"
        lignes={3}
        facultatif
      />
      <ActionsFormulaire
        libelle="Créer le profil enseignant"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

/**
 * `employe` : fiche d'employé à laquelle ajouter un profil s'il n'y en a pas.
 * Le statut d'un salarié suit celui de son emploi ; celui d'un bénévole se
 * règle ici.
 */
export function SectionProfilEnseignant({
  profil,
  employe,
}: {
  profil: Profil | null;
  employe?: { id: string; enActivite: boolean };
}) {
  const { peut } = usePermissions();
  const [ouvert, setOuvert] = React.useState(false);
  const gerable = peut("teacher.manage");
  const ajoutable = !profil && gerable && employe?.enActivite === true;
  return (
    <SectionPage
      titre="Enseignement"
      actions={
        profil && gerable ? (
          <Button variant="ghost" onClick={() => setOuvert(true)}>
            Modifier le profil
          </Button>
        ) : null
      }
    >
      {profil ? (
        <ListeDefinitions
          elements={[
            { libelle: "Niveau", valeur: TYPES_ENSEIGNANT[profil.teacher_type] },
            { libelle: "Code", valeur: profil.code },
            { libelle: "Qualifications", valeur: profil.qualifications },
          ]}
        />
      ) : (
        <p className="text-small text-texte-2">
          Cette personne n&apos;enseigne pas.
        </p>
      )}
      {ajoutable ? (
        <Button
          variant="secondary"
          className="self-start"
          onClick={() => setOuvert(true)}
        >
          Créer un profil enseignant
        </Button>
      ) : null}
      <Sheet open={ouvert} onOpenChange={setOuvert}>
        <SheetContent
          titre={profil ? "Profil enseignant" : "Créer un profil enseignant"}
        >
          {profil ? (
            <FormulaireProfil
              profil={profil}
              statutModifiable={employe === undefined}
              surFin={() => setOuvert(false)}
            />
          ) : employe ? (
            <AjoutProfil
              employe={employe.id}
              surFin={() => setOuvert(false)}
            />
          ) : null}
        </SheetContent>
      </Sheet>
    </SectionPage>
  );
}
