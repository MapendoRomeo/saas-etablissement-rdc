"use client";

/** Corriger une ligne d'un import, ou décider d'un doublon probable. */

import * as React from "react";
import Link from "next/link";
import { toast } from "sonner";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  useFormulaire,
  type OptionChoix,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { BlocRepliable } from "@/features/eleves/champs-eleve";
import { useCategories, useClasses } from "@/features/eleves/donnees";
import type {
  DoublonDeLigne,
  LigneImport,
  ResumeImport,
} from "@/features/eleves/import-types";
import { LIBELLES_GENRE, LIBELLES_RELATION } from "@/features/eleves/libelles";
import { ErreurApi, useEcriture, useInvalider } from "@/lib/api/requetes";

const CLES_ELEVE = [
  "last_name",
  "middle_name",
  "first_name",
  "gender",
  "birth_date",
  "class",
  "category",
] as const;
const CLES_COMPLEMENTS = [
  "matricule",
  "permit_number",
  "birth_place",
  "nationality",
  "phone",
  "email",
  "address",
] as const;
const PARTIES_TUTEUR = [
  "last_name",
  "middle_name",
  "first_name",
  "relationship",
  "phone",
  "email",
  "occupation",
] as const;
const clesTuteur = (rang: 1 | 2) =>
  PARTIES_TUTEUR.map((partie) => `guardian${rang}_${partie}`);
const CLES = [
  ...CLES_ELEVE,
  ...CLES_COMPLEMENTS,
  ...clesTuteur(1),
  ...clesTuteur(2),
];

/* Le serveur juge chaque case, comme il l'a fait du fichier. */
const SCHEMA = z.record(z.string(), z.string());

const memes = (libelles: Record<string, string>) =>
  Object.values(libelles).map((libelle) => ({ valeur: libelle, libelle }));

/** Ce qu'écrit le fichier reste visible, même s'il n'est pas une valeur admise. */
function avecLecture(
  options: readonly OptionChoix[],
  lue: string | undefined,
): readonly OptionChoix[] {
  return !lue || options.some(({ valeur }) => valeur === lue)
    ? options
    : [{ valeur: lue, libelle: `« ${lue} »` }, ...options];
}

export type SaisieLigne = {
  line: number;
  version: number;
  values?: Record<string, string>;
  /** Vide : revenir sur sa décision. */
  decision?: "create" | "skip" | "";
};

export function useCorrection(importId: string) {
  return useEcriture<SaisieLigne, LigneImport>({
    methode: "PUT",
    chemin: `/students/imports/${importId}/rows`,
    invalide: ["/students/imports"],
  });
}

/** « Kabila Aline, ELV-2026-00001, 1re A » : de quoi reconnaître l'élève. */
export function CiterDoublon({ doublon }: { doublon: DoublonDeLigne }) {
  const { student: eleve, line, display_name, reasons } = doublon;
  const motifs = reasons.join(", ").toLowerCase();
  return (
    <>
      {eleve ? (
        <>
          <Link
            href={`/eleves/${eleve.id}`}
            target="_blank"
            className="font-semibold text-action underline-offset-4 hover:underline"
          >
            {eleve.display_name}
            <span className="sr-only"> (nouvel onglet)</span>
          </Link>
          {[eleve.matricule, eleve.class?.display_name]
            .filter(Boolean)
            .map((detail) => `, ${detail}`)
            .join("")}
        </>
      ) : (
        `${display_name}, ligne ${line} de ce fichier`
      )}
      {motifs ? ` : ${motifs}.` : "."}
    </>
  );
}

export function FeuilleLigne({
  resume,
  ligne: ouverte,
  surFermeture,
}: {
  resume: ResumeImport;
  ligne: LigneImport;
  surFermeture: () => void;
}) {
  /** Après un envoi, la ligne telle que le serveur la relit. */
  const [ligne, setLigne] = React.useState(ouverte);
  const { classes } = useClasses(resume.academic_year.id);
  const categories = useCategories();
  const invalider = useInvalider();
  const corriger = useCorrection(resume.id);
  const formulaire = useFormulaire({
    schema: SCHEMA,
    valeurs: Object.fromEntries(
      CLES.map((cle) => [cle, ouverte.values[cle] ?? ""]),
    ),
  });
  const { setError } = formulaire;
  React.useEffect(() => {
    for (const { field, message } of ligne.errors) {
      setError(field, { type: "serveur", message });
    }
  }, [ligne, setError]);

  async function envoyer(saisie: Record<string, string>) {
    const values = Object.fromEntries(
      Object.entries(saisie).filter(
        ([cle, texte]) => texte.trim() !== (ligne.values[cle] ?? ""),
      ),
    );
    if (Object.keys(values).length === 0) return surFermeture();
    try {
      const relue = await corriger.mutateAsync({
        line: ligne.line,
        version: ligne.version,
        values,
      });
      setLigne(relue);
      if (relue.errors.length > 0) return;
      toast.success(
        relue.state === "duplicate"
          ? `Ligne ${relue.line} corrigée. Cet élève est peut-être déjà enregistré.`
          : `Ligne ${relue.line} corrigée : elle est prête.`,
      );
      surFermeture();
    } catch (erreur) {
      // Quelqu'un a corrigé la même ligne : la liste montre sa version.
      if (erreur instanceof ErreurApi && erreur.statut === 409) {
        await invalider("/students/imports");
      }
      throw erreur;
    }
  }

  const decider = (decision: "create" | "skip") =>
    corriger.mutate(
      { line: ligne.line, version: ligne.version, decision },
      { onSuccess: surFermeture },
    );

  /** Un bloc vide et sans erreur se replie : la plupart des lignes n'en ont pas besoin. */
  const utile = (cles: readonly string[]) =>
    cles.some(
      (cle) =>
        ligne.values[cle] || ligne.errors.some(({ field }) => field === cle),
    );
  const complements = (
    <>
      <RangeeChamps>
        <ChampTexte
          nom="matricule"
          libelle="Matricule"
          aide="Attribué automatiquement s'il est vide."
          facultatif
        />
        <ChampTexte nom="permit_number" libelle="Numéro permanent" facultatif />
      </RangeeChamps>
      <RangeeChamps>
        <ChampTexte nom="birth_place" libelle="Lieu de naissance" facultatif />
        <ChampTexte nom="nationality" libelle="Nationalité" facultatif />
      </RangeeChamps>
      <RangeeChamps>
        <ChampTexte nom="phone" libelle="Téléphone de l'élève" facultatif />
        <ChampTexte nom="email" libelle="E-mail de l'élève" facultatif />
      </RangeeChamps>
      <ChampTexte nom="address" libelle="Adresse" facultatif />
    </>
  );
  return (
    <Sheet
      open
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
    >
      <SheetContent titre={`Ligne ${ligne.line}`} description={resume.file_name}>
        <Formulaire formulaire={formulaire} surEnvoi={envoyer} className="gap-8">
          {ligne.duplicates.length > 0 && ligne.decision !== "create" ? (
            <Alerte ton="attention" titre="Peut-être déjà enregistré">
              <ul className="flex flex-col gap-1">
                {ligne.duplicates.map((doublon) => (
                  <li key={doublon.student?.id ?? doublon.line}>
                    <CiterDoublon doublon={doublon} />
                  </li>
                ))}
              </ul>
              <div className="mt-3 flex flex-wrap gap-2">
                <Button
                  variant="secondary"
                  disabled={corriger.isPending || ligne.errors.length > 0}
                  onClick={() => decider("create")}
                >
                  Importer quand même
                </Button>
                <Button
                  variant="ghost"
                  disabled={corriger.isPending}
                  onClick={() => decider("skip")}
                >
                  Laisser de côté
                </Button>
              </div>
            </Alerte>
          ) : null}
          <SectionPage titre="Élève">
            <RangeeChamps>
              <ChampTexte nom="last_name" libelle="Nom" />
              <ChampTexte nom="middle_name" libelle="Post-nom" facultatif />
            </RangeeChamps>
            <RangeeChamps>
              <ChampTexte nom="first_name" libelle="Prénom" />
              <ChampChoix
                nom="gender"
                libelle="Sexe"
                options={avecLecture(memes(LIBELLES_GENRE), ligne.values.gender)}
              />
            </RangeeChamps>
            <RangeeChamps>
              <ChampTexte
                nom="birth_date"
                libelle="Date de naissance"
                aide="Jour/mois/année, par exemple 14/03/2012."
              />
              <ChampChoix
                nom="class"
                libelle="Classe"
                optionVide="Sans classe pour l'instant"
                invite="Choisir la classe"
                options={avecLecture(
                  classes
                    .filter(({ status }) => status === "active")
                    .map(({ display_name }) => ({
                      valeur: display_name,
                      libelle: display_name,
                    })),
                  ligne.values.class,
                )}
                facultatif
              />
            </RangeeChamps>
            {categories.length > 0 || ligne.values.category ? (
              <ChampChoix
                nom="category"
                libelle="Catégorie"
                optionVide="Aucune"
                options={avecLecture(
                  categories.map(({ name }) => ({ valeur: name, libelle: name })),
                  ligne.values.category,
                )}
                facultatif
              />
            ) : null}
            {utile(CLES_COMPLEMENTS) ? (
              complements
            ) : (
              <BlocRepliable titre="Autres renseignements (facultatif)">
                {complements}
              </BlocRepliable>
            )}
          </SectionPage>
          <SectionPage titre="Tuteur principal">
            <ChampsDuTuteur rang={1} ligne={ligne} />
          </SectionPage>
          {utile(clesTuteur(2)) ? (
            <SectionPage titre="Second tuteur">
              <ChampsDuTuteur rang={2} ligne={ligne} />
            </SectionPage>
          ) : (
            <BlocRepliable titre="Ajouter un second tuteur">
              <ChampsDuTuteur rang={2} ligne={ligne} />
            </BlocRepliable>
          )}
          <ActionsFormulaire
            libelle="Enregistrer la ligne"
            surAnnulation={surFermeture}
          />
        </Formulaire>
      </SheetContent>
    </Sheet>
  );
}

function ChampsDuTuteur({ rang, ligne }: { rang: 1 | 2; ligne: LigneImport }) {
  const nom = (partie: string) => `guardian${rang}_${partie}`;
  const second = rang === 2;
  return (
    <>
      <RangeeChamps>
        <ChampTexte nom={nom("last_name")} libelle="Nom du tuteur" facultatif={second} />
        <ChampTexte
          nom={nom("middle_name")}
          libelle="Post-nom du tuteur"
          facultatif
        />
      </RangeeChamps>
      <RangeeChamps>
        <ChampTexte
          nom={nom("first_name")}
          libelle="Prénom du tuteur"
          facultatif={second}
        />
        <ChampChoix
          nom={nom("relationship")}
          libelle="Lien avec l'élève"
          optionVide={second ? "Aucun" : undefined}
          options={avecLecture(
            memes(LIBELLES_RELATION),
            ligne.values[nom("relationship")],
          )}
          facultatif={second}
        />
      </RangeeChamps>
      <RangeeChamps>
        <ChampTexte
          nom={nom("phone")}
          libelle="Téléphone"
          type="tel"
          aide={second ? undefined : "Ou une adresse e-mail."}
          facultatif={second}
        />
        <ChampTexte nom={nom("email")} libelle="E-mail" facultatif />
      </RangeeChamps>
      <ChampTexte nom={nom("occupation")} libelle="Profession" facultatif />
    </>
  );
}
