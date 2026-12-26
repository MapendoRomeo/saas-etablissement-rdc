"use client";

/**
 * Heures par semaine et dates d'une affectation (FR-TCH-003) : corriger celle en place,
 * ou prévoir la suivante. L'accès de l'enseignant suit ces dates.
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
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { heures } from "@/features/personnel/libelles";
import type { Enseignant } from "@/features/personnel/types";
import { useEcriture } from "@/lib/api/requetes";
import { aujourdhui, parseLocalizedNumber } from "@/lib/format";
import { useAnnee } from "@/lib/session";

const RELIRE = ["/staff", "/academics/classes", "/timetable"];

/** « 3,5 » → « 3.5 » ; vide : les heures prévues au programme de la classe. */
const heuresOptionnelles = z
  .string()
  .refine((saisie) => {
    if (saisie.trim() === "") return true;
    const valeur = parseLocalizedNumber(saisie);
    return (
      valeur !== null &&
      valeur > 0 &&
      valeur <= 60 &&
      Number.isInteger(Math.round(valeur * 1000) / 100)
    );
  }, "De 0,1 à 60 heures, avec une décimale au plus.")
  .transform((saisie) => {
    const texte = saisie.replace(/\s/g, "").replace(",", ".");
    return texte === "" ? null : texte;
  });

function ChampHeures({ duCours }: { duCours: string | null }) {
  return (
    <ChampTexte
      nom="weekly_hours"
      libelle="Heures par semaine"
      inputMode="decimal"
      facultatif
      aide={
        duCours
          ? `Vide : ${heures(duCours)}, comme le prévoit la classe.`
          : "Vide : les heures prévues pour ce cours."
      }
      className="max-w-60"
    />
  );
}

/** Affectation en place, ou prévue, dont on corrige les heures et la fin. */
export type AffectationCorrigee = {
  id: string;
  genre: "homeroom" | "courses";
  /** « Mathématiques en 1re A » */
  libelle: string;
  enseignant: string;
  /** Heures prévues pour ce cours, quand cette personne n'en a pas de propres. */
  duCours: string | null;
  heures: string | null;
  debut: string;
  fin: string | null;
  version: number;
};

const schemaCorrection = z.object({
  weekly_hours: heuresOptionnelles,
  end_date: dateOptionnelle(),
});

function FormulaireCorrection({
  affectation,
  surFin,
}: {
  affectation: AffectationCorrigee;
  surFin: () => void;
}) {
  const { genre, id, version, debut } = affectation;
  const formulaire = useFormulaire({
    schema: schemaCorrection,
    valeurs: {
      weekly_hours: affectation.heures?.replace(".", ",") ?? "",
      end_date: affectation.fin ?? "",
    },
  });
  const corriger = useEcriture<z.output<typeof schemaCorrection>>({
    methode: "PUT",
    chemin: `/staff/assignments/${genre}/${id}`,
    corps: (saisie) => ({ ...saisie, version }),
    invalide: RELIRE,
    succes: "Affectation enregistrée.",
    apresSucces: surFin,
  });
  const jour = aujourdhui();
  return (
    <Formulaire formulaire={formulaire} surEnvoi={corriger.mutateAsync}>
      {genre === "courses" ? (
        <ChampHeures duCours={affectation.duCours} />
      ) : null}
      <ChampDate
        nom="end_date"
        libelle="Dernier jour"
        facultatif
        aide="Vide : jusqu'à la fin de l'année. Le lendemain, l'accès se ferme seul."
        min={debut > jour ? debut : jour}
        className="max-w-60"
      />
      <ActionsFormulaire
        libelle="Enregistrer l'affectation"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

export function DialogueCorrection({
  affectation,
  surFermeture,
}: {
  /** `null` : dialogue fermé. */
  affectation: AffectationCorrigee | null;
  surFermeture: () => void;
}) {
  return (
    <Sheet
      open={affectation !== null}
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
    >
      <SheetContent
        titre={
          affectation?.genre === "courses" ? "Heures et dates" : "Date de fin"
        }
        description={
          affectation
            ? `${affectation.libelle}, ${affectation.enseignant}.`
            : undefined
        }
      >
        {affectation ? (
          <FormulaireCorrection
            key={affectation.id}
            affectation={affectation}
            surFin={surFermeture}
          />
        ) : null}
      </SheetContent>
    </Sheet>
  );
}

/** Classe ou cours dont on prévoit le prochain enseignant. */
export type PostePrevu = {
  genre: "homeroom" | "courses";
  libelle: string;
  corps: { class_id: string } | { class_subject_id: string };
  duCours: string | null;
  enPlace: { id: string; enseignant: string } | null;
};

const schemaPrevision = z.object({
  teacher_id: choixRequis("Choisissez l'enseignant."),
  start_date: dateRequise("Indiquez le premier jour."),
  end_date: dateOptionnelle(),
  weekly_hours: heuresOptionnelles,
});

function FormulairePrevision({
  poste,
  surFin,
}: {
  poste: PostePrevu;
  surFin: () => void;
}) {
  const { annee } = useAnnee();
  const [alertes, setAlertes] = React.useState<string[] | null>(null);
  const formulaire = useFormulaire({
    schema: schemaPrevision,
    valeurs: { teacher_id: "", start_date: "", end_date: "", weekly_hours: "" },
  });
  const debut = formulaire.watch("start_date");
  const prevoir = useEcriture<
    z.output<typeof schemaPrevision>,
    { warnings: { message: string }[] }
  >({
    chemin: `/staff/assignments/${poste.genre}`,
    corps: ({ weekly_hours, ...saisie }) => ({
      ...saisie,
      ...poste.corps,
      ...(poste.genre === "courses" ? { weekly_hours } : {}),
      replaces_id: poste.enPlace?.id ?? null,
    }),
    invalide: RELIRE,
    succes: "Affectation enregistrée.",
    apresSucces: ({ warnings }) => {
      if (warnings.length === 0) surFin();
      else setAlertes(warnings.map(({ message }) => message));
    },
  });
  if (alertes) {
    return (
      <div className="flex flex-col gap-4">
        <Alerte ton="attention" titre="Affectation enregistrée, à vérifier">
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
    <Formulaire formulaire={formulaire} surEnvoi={prevoir.mutateAsync}>
      <ChampRecherche<Enseignant>
        nom="teacher_id"
        libelle="Enseignant"
        chemin="/staff/teachers"
        parametres={{ assignable: true, year_id: annee?.id }}
        cleDe={(enseignant) => enseignant.id}
        libelleDe={(enseignant) => enseignant.display_name}
        detailDe={(enseignant) =>
          `${heures(enseignant.assigned_hours)} confiées`
        }
        invite="Rechercher un enseignant"
        aucun="Aucun enseignant disponible ne correspond."
      />
      <RangeeChamps>
        <ChampDate nom="start_date" libelle="Premier jour" />
        <ChampDate
          nom="end_date"
          libelle="Dernier jour"
          facultatif
          aide="Vide : la fin de l'année."
          min={debut || undefined}
        />
      </RangeeChamps>
      {poste.genre === "courses" ? (
        <ChampHeures duCours={poste.duCours} />
      ) : null}
      {poste.enPlace ? (
        <p className="text-small text-texte-2">
          {poste.enPlace.enseignant} garde l&apos;accès jusqu&apos;à la veille,
          puis le relais se fait seul.
        </p>
      ) : null}
      <ActionsFormulaire
        libelle="Enregistrer l'affectation"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

export function DialoguePrevision({
  poste,
  surFermeture,
}: {
  /** `null` : dialogue fermé. */
  poste: PostePrevu | null;
  surFermeture: () => void;
}) {
  return (
    <Sheet
      open={poste !== null}
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
    >
      <SheetContent
        titre={poste?.enPlace ? "Prévoir un changement" : "Affecter à des dates"}
        description={poste ? `${poste.libelle}.` : undefined}
      >
        {poste ? (
          <FormulairePrevision poste={poste} surFin={surFermeture} />
        ) : null}
      </SheetContent>
    </Sheet>
  );
}
