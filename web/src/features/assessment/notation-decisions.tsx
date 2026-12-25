"use client";

/** Règles de décision : seuils et libellés choisis par l'école, repris tels
 * quels sur les bulletins. */

import * as React from "react";
import { Pencil, Plus } from "lucide-react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampInterrupteur,
  ChampTexte,
  Formulaire,
  decimalRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { enChamp, enDecimal } from "@/features/assessment/outils";
import { useGrades, type GradeNotation } from "@/features/assessment/structure";
import type { Liste, RegleDecision } from "@/features/assessment/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDecimal, parseLocalizedNumber } from "@/lib/format";

const facultatif = (message: string, max: number) =>
  z.string().refine((texte) => {
    if (texte.trim() === "") return true;
    const valeur = parseLocalizedNumber(texte);
    return valeur !== null && valeur >= 0 && valeur <= max;
  }, message);

const schema = z.object({
  name: texteRequis("Donnez un nom à la règle.", 100),
  grade_id: z.string(),
  section_id: z.string(),
  pass_percentage: decimalRequis(
    "Indiquez un pourcentage entre 0 et 100.",
    100,
  ),
  passed: texteRequis("Indiquez le libellé d'une réussite.", 100),
  failed: texteRequis("Indiquez le libellé d'un échec.", 100),
  conditional: z.string().max(100, "100 caractères au maximum."),
  conditional_min_percentage: facultatif(
    "Indiquez un pourcentage entre 0 et 100.",
    100,
  ),
  min_subject_percentage: facultatif(
    "Indiquez un pourcentage entre 0 et 100.",
    100,
  ),
  max_failed_subjects: facultatif("Indiquez un nombre de cours.", 50).refine(
    (texte) => /^\s*\d*\s*$/.test(texte),
    "Indiquez un nombre entier de cours.",
  ),
  active: z.boolean(),
});

const CORRESPONDANCES = {
  "decision_labels.passed": "passed",
  "decision_labels.failed": "failed",
  "decision_labels.conditional": "conditional",
  "conditions.conditional_min_percentage": "conditional_min_percentage",
  "conditions.min_subject_percentage": "min_subject_percentage",
  "conditions.max_failed_subjects": "max_failed_subjects",
};

function FormulaireRegle({
  regle,
  grades,
  anneeId,
  surFin,
}: {
  regle?: RegleDecision;
  grades: GradeNotation[];
  anneeId: string;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      name: regle?.name ?? "Règle générale",
      grade_id: regle?.grade?.id ?? "",
      section_id: regle?.section?.id ?? "",
      pass_percentage: enChamp(regle?.pass_percentage ?? "50"),
      passed: regle?.decision_labels.passed ?? "",
      failed: regle?.decision_labels.failed ?? "",
      conditional: regle?.decision_labels.conditional ?? "",
      conditional_min_percentage: enChamp(
        regle?.conditions.conditional_min_percentage,
      ),
      min_subject_percentage: enChamp(
        regle?.conditions.min_subject_percentage,
      ),
      max_failed_subjects:
        regle?.conditions.max_failed_subjects?.toString() ?? "",
      active: regle?.active ?? true,
    },
  });
  const enregistrer = useEcriture<z.output<typeof schema>, RegleDecision>({
    methode: regle ? "PUT" : "POST",
    chemin: regle
      ? `/assessment/decision-rules/${regle.id}`
      : "/assessment/decision-rules",
    corps: (saisie) => ({
      academic_year_id: anneeId,
      name: saisie.name,
      grade_id: saisie.grade_id || null,
      section_id: saisie.section_id || null,
      pass_percentage: saisie.pass_percentage,
      conditions: {
        min_subject_percentage: enDecimal(saisie.min_subject_percentage) || null,
        max_failed_subjects: saisie.max_failed_subjects.trim()
          ? Number(saisie.max_failed_subjects)
          : null,
        conditional_min_percentage:
          enDecimal(saisie.conditional_min_percentage) || null,
      },
      decision_labels: {
        passed: saisie.passed,
        failed: saisie.failed,
        conditional: saisie.conditional.trim() || null,
      },
      active: saisie.active,
      version: regle?.version,
    }),
    invalide: ["/assessment"],
    succes: "Règle enregistrée.",
    apresSucces: surFin,
  });
  const gradeId = useWatch({ control: formulaire.control, name: "grade_id" });
  const grade = grades.find((g) => g.id === gradeId);
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={enregistrer.mutateAsync}
      correspondances={CORRESPONDANCES}
    >
      <ChampTexte nom="name" libelle="Nom" maxLength={100} />
      <ChampChoix
        nom="grade_id"
        libelle="Grade"
        facultatif
        optionVide="Toute l'école"
        invite="Toute l'école"
        aide="Une règle propre à un grade prime sur celle de l'école."
        options={grades.map((g) => ({ valeur: g.id, libelle: g.name }))}
      />
      {grade && grade.sections.length > 0 ? (
        <ChampChoix
          nom="section_id"
          libelle="Section"
          facultatif
          optionVide="Toutes les sections"
          invite="Toutes les sections"
          options={grade.sections.map((s) => ({
            valeur: s.id,
            libelle: s.name,
          }))}
        />
      ) : null}
      <ChampTexte
        nom="pass_percentage"
        libelle="Réussite à partir de (%)"
        inputMode="decimal"
        className="max-w-60"
      />
      <ChampTexte
        nom="passed"
        libelle="Libellé d'une réussite"
        placeholder="Par exemple : Réussit"
        aide="Écrit tel quel sur le bulletin."
        maxLength={100}
      />
      <ChampTexte
        nom="failed"
        libelle="Libellé d'un échec"
        placeholder="Par exemple : Double"
        maxLength={100}
      />
      <ChampTexte
        nom="min_subject_percentage"
        libelle="Un cours est réussi à partir de (%)"
        inputMode="decimal"
        facultatif
        className="max-w-60"
      />
      <ChampTexte
        nom="max_failed_subjects"
        libelle="Cours en échec tolérés"
        inputMode="numeric"
        facultatif
        className="max-w-60"
        aide="Au-delà, l'élève n'est pas déclaré en réussite."
      />
      <ChampTexte
        nom="conditional_min_percentage"
        libelle="Décision conditionnelle à partir de (%)"
        inputMode="decimal"
        facultatif
        className="max-w-60"
      />
      <ChampTexte
        nom="conditional"
        libelle="Libellé d'une décision conditionnelle"
        facultatif
        placeholder="Par exemple : À délibérer"
        maxLength={100}
      />
      {regle ? (
        <ChampInterrupteur nom="active" libelle="Règle active" />
      ) : null}
      <ActionsFormulaire
        libelle="Enregistrer la règle"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

export function EcranDecisions({
  anneeId,
  modifiable,
}: {
  anneeId: string;
  modifiable: boolean;
}) {
  const lecture = useLecture<Liste<RegleDecision>>(
    "/assessment/decision-rules",
    { parametres: { year_id: anneeId } },
  );
  const { grades } = useGrades();
  const [edition, setEdition] = React.useState<RegleDecision | "nouvelle" | null>(
    null,
  );
  const fermer = () => setEdition(null);
  const ajouter = modifiable ? (
    <Button onClick={() => setEdition("nouvelle")}>
      <Plus aria-hidden="true" className="size-4.5" />
      Ajouter une règle
    </Button>
  ) : null;
  return (
    <>
      <EtatLecture
        lecture={lecture}
        titreErreur="Les règles n'ont pas pu être chargées."
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            title="Aucune règle de décision."
            description="Elle fixe à partir de quel pourcentage un élève réussit, et les mots écrits sur le bulletin. Elle est nécessaire pour publier les bulletins."
            action={ajouter ?? undefined}
          />
        }
      >
        {({ items }) => (
          <div className="flex flex-col gap-3">
            {ajouter ? <div className="flex justify-end">{ajouter}</div> : null}
            <Tableau
              legende="Règles de décision"
              lignes={items}
              cle={(r) => r.id}
              colonnes={[
                { cle: "nom", titre: "Règle", rendu: (r) => r.name },
                {
                  cle: "portee",
                  titre: "S'applique à",
                  rendu: (r) =>
                    [r.grade?.name, r.section?.name]
                      .filter(Boolean)
                      .join(", ") || "Toute l'école",
                },
                {
                  cle: "seuil",
                  titre: "Réussite dès",
                  alignement: "droite",
                  mobile: "valeur",
                  rendu: (r) => `${formatDecimal(r.pass_percentage)} %`,
                },
                {
                  cle: "libelles",
                  titre: "Libellés",
                  className: "pl-6",
                  rendu: (r) =>
                    [
                      r.decision_labels.passed,
                      r.decision_labels.conditional,
                      r.decision_labels.failed,
                    ]
                      .filter(Boolean)
                      .join(" · "),
                },
                {
                  cle: "etat",
                  titre: "État",
                  secondaire: true,
                  rendu: (r) => (r.active ? "Active" : "Désactivée"),
                },
              ]}
              actions={
                modifiable
                  ? (r) => (
                      <Button
                        variant="ghost"
                        size="icone"
                        aria-label={`Modifier ${r.name}`}
                        onClick={() => setEdition(r)}
                      >
                        <Pencil aria-hidden="true" className="size-4.5" />
                      </Button>
                    )
                  : undefined
              }
            />
          </div>
        )}
      </EtatLecture>
      <Sheet
        open={edition !== null}
        onOpenChange={(ouvert) => !ouvert && fermer()}
      >
        <SheetContent
          titre={
            edition === "nouvelle" ? "Ajouter une règle" : "Modifier la règle"
          }
        >
          {edition !== null ? (
            <FormulaireRegle
              key={edition === "nouvelle" ? "nouvelle" : edition.id}
              regle={edition === "nouvelle" ? undefined : edition}
              grades={grades}
              anneeId={anneeId}
              surFin={fermer}
            />
          ) : null}
        </SheetContent>
      </Sheet>
    </>
  );
}
