"use client";

/**
 * Remplacer un enseignant pour une période (FR-TCH-005, FR-TTB-006) : le même geste
 * pour une classe, un cours, un seul jour, ou tous ses cours pendant un congé. Son
 * affectation ne bouge pas : tout lui revient le lendemain du dernier jour.
 */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampDate,
  ChampRecherche,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  choixRequis,
  dateOptionnelle,
  dateRequise,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { heures } from "@/features/personnel/libelles";
import type { Enseignant, Remplacement } from "@/features/personnel/types";
import { useEcriture } from "@/lib/api/requetes";
import { aujourdhui } from "@/lib/format";
import { useAnnee } from "@/lib/session";

/** Cours de classe, ou titulariat d'une classe, qu'on peut confier. */
export type ObjetConfie = {
  /** `class_subject_id` d'un cours, identifiant de la classe pour un titulariat. */
  id: string;
  genre: "cours" | "titulariat";
  libelle: string;
};

/** Ce qu'il faut savoir avant de le choisir : il est pris, absent, ou ne pourra rien saisir. */
const disponibilite = ({ assigned_hours, employee, has_account }: Enseignant) =>
  [
    `${heures(assigned_hours)} confiées`,
    employee?.status === "on_leave" ? "en congé" : null,
    has_account ? null : "sans compte",
  ]
    .filter(Boolean)
    .join(", ");

type Reponse = {
  items: Remplacement[];
  warnings: { code: string; message: string }[];
};

const schema = z.object({
  substitute_id: choixRequis("Choisissez le remplaçant."),
  start_date: dateRequise("Indiquez le premier jour."),
  end_date: dateOptionnelle(),
  reason: texteRequis("Indiquez le motif.", 300),
});

function FormulaireRemplacement({
  remplace,
  objets,
  preselection,
  motif,
  surFin,
}: {
  remplace: string;
  objets: readonly ObjetConfie[];
  preselection?: readonly string[];
  motif: string;
  surFin: () => void;
}) {
  const { annee } = useAnnee();
  const [choisis, setChoisis] = React.useState<ReadonlySet<string>>(
    () => new Set(preselection ?? objets.map(({ id }) => id)),
  );
  const [alertes, setAlertes] = React.useState<string[] | null>(null);
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      substitute_id: "",
      start_date: aujourdhui(),
      end_date: "",
      reason: motif,
    },
  });
  const debut = formulaire.watch("start_date");
  const deGenre = (genre: ObjetConfie["genre"]) =>
    objets
      .filter((objet) => objet.genre === genre && choisis.has(objet.id))
      .map(({ id }) => id);
  const remplacer = useEcriture<z.output<typeof schema>, Reponse>({
    chemin: "/staff/replacements",
    corps: (saisie) => ({
      ...saisie,
      courses: deGenre("cours"),
      homerooms: deGenre("titulariat"),
    }),
    invalide: ["/staff", "/timetable", "/attendance"],
    succes: "Remplacement enregistré.",
    apresSucces: ({ warnings }) => {
      if (warnings.length === 0) surFin();
      else setAlertes(warnings.map(({ message }) => message));
    },
  });

  if (alertes) {
    return (
      <div className="flex flex-col gap-4">
        <Alerte ton="attention" titre="Remplacement enregistré, à vérifier">
          {alertes.map((message) => (
            <p key={message}>{message}</p>
          ))}
        </Alerte>
        <Button className="self-start" onClick={surFin}>
          J&apos;ai compris
        </Button>
      </div>
    );
  }

  return (
    <Formulaire formulaire={formulaire} surEnvoi={remplacer.mutateAsync}>
      <ChampRecherche<Enseignant>
        nom="substitute_id"
        libelle="Remplaçant"
        chemin="/staff/teachers"
        parametres={{ assignable: true, year_id: annee?.id }}
        cleDe={(enseignant) => enseignant.id}
        libelleDe={(enseignant) => enseignant.display_name}
        detailDe={disponibilite}
        invite="Rechercher un enseignant"
        aucun="Aucun enseignant disponible ne correspond."
      />
      <RangeeChamps>
        <ChampDate nom="start_date" libelle="Du" />
        <ChampDate
          nom="end_date"
          libelle="Au"
          facultatif
          aide="Vide : un seul jour."
          min={debut || aujourdhui()}
        />
      </RangeeChamps>
      <ChampTexte
        nom="reason"
        libelle="Motif"
        aide="Lu par la direction seulement."
      />
      {objets.length > 1 ? (
        <fieldset className="flex flex-col gap-1">
          <legend className="mb-1.5 text-small font-medium">
            Ce qui lui est confié
          </legend>
          {objets.map((objet) => (
            <label
              key={objet.id}
              className="flex min-h-9 items-center gap-3 text-small"
            >
              <Checkbox
                checked={choisis.has(objet.id)}
                onCheckedChange={(coche) =>
                  setChoisis((avant) => {
                    const apres = new Set(avant);
                    if (coche === true) apres.add(objet.id);
                    else apres.delete(objet.id);
                    return apres;
                  })
                }
              />
              {objet.libelle}
            </label>
          ))}
          {choisis.size === 0 ? (
            <p role="alert" className="text-caption text-danger">
              Gardez au moins un cours ou une classe.
            </p>
          ) : null}
        </fieldset>
      ) : null}
      <p className="text-small text-texte-2">
        {remplace} garde la lecture pendant cette période, puis tout lui revient
        le lendemain du dernier jour.
      </p>
      <ActionsFormulaire
        libelle="Enregistrer le remplacement"
        surAnnulation={surFin}
        desactive={choisis.size === 0}
      />
    </Formulaire>
  );
}

export function DialogueRemplacement({
  ouvert,
  surFermeture,
  remplace,
  objets,
  preselection,
  motif = "",
}: {
  ouvert: boolean;
  surFermeture: () => void;
  /** Nom de la personne remplacée. */
  remplace: string;
  objets: readonly ObjetConfie[];
  /** Objets cochés à l'ouverture ; tous par défaut. */
  preselection?: readonly string[];
  motif?: string;
}) {
  return (
    <Sheet
      open={ouvert}
      onOpenChange={(suivant) => {
        if (!suivant) surFermeture();
      }}
    >
      <SheetContent
        titre={`Remplacer ${remplace}`}
        description={
          objets.length === 1
            ? `${objets[0]!.libelle}, pour une période.`
            : "Pour quelques jours ou quelques semaines."
        }
      >
        {ouvert ? (
          <FormulaireRemplacement
            remplace={remplace}
            objets={objets}
            preselection={preselection}
            motif={motif}
            surFin={surFermeture}
          />
        ) : null}
      </SheetContent>
    </Sheet>
  );
}
