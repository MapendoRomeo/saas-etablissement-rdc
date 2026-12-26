"use client";

/** Barèmes par grade, section et matière. */

import * as React from "react";
import { Copy, Lock, Pencil, Plus } from "lucide-react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampInterrupteur,
  ChampSegmente,
  ChampTexte,
  Formulaire,
  choixRequis,
  decimalRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { enChamp, enDecimal } from "@/features/assessment/outils";
import { useGrades, type GradeNotation } from "@/features/assessment/structure";
import type {
  Bareme,
  Categorie,
  Liste,
  ModeleMaxima,
  Reference,
} from "@/features/assessment/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDecimal } from "@/lib/format";

const MODELES: Record<
  ModeleMaxima,
  { libelle: string; continu: string; examen: string }
> = {
  "10_10_20_40": { libelle: "10 / 20", continu: "10", examen: "20" },
  "20_20_40_80": { libelle: "20 / 40", continu: "20", examen: "40" },
  custom: { libelle: "Personnalisé", continu: "", examen: "" },
};

const maximum = decimalRequis("Indiquez un maximum supérieur à zéro.", 9999.99);

/** Vide : le repêchage est ouvert à tous. */
const seuilRepechage = z
  .string()
  .trim()
  .refine(
    (texte) =>
      texte === "" ||
      (/^\d{1,3}(?:[.,]\d{1,2})?$/.test(texte) &&
        Number(enDecimal(texte)) > 0 &&
        Number(enDecimal(texte)) <= 100),
    "Indiquez un pourcentage entre 0 et 100, ou laissez vide.",
  );

const schema = z.object({
  grade_id: choixRequis("Choisissez un grade."),
  section_id: z.string(),
  subject_id: z.string(),
  maxima_scheme: choixRequis("Choisissez un modèle de maxima."),
  maxima: z.record(z.string(), z.string()),
  par_periode: z.boolean(),
  /** Par catégorie puis par période ; vide : le maximum commun. */
  propres: z.record(z.string(), z.record(z.string(), z.string())),
  pass_threshold: decimalRequis("Indiquez un pourcentage entre 0 et 100.", 100),
  absence_rule: choixRequis("Choisissez comment compter une absence."),
  remedial_enabled: z.boolean(),
  remedial_rule: z.string(),
  remedial_max_percentage: seuilRepechage,
  active: z.boolean(),
});

type Valeurs = z.input<typeof schema>;

export type PeriodeBareme = {
  id: string;
  name: string;
  parent_period_id: string | null;
};

/**
 * Où un maximum peut différer : un travail journalier appartient à une période, un
 * examen au semestre entier. Le repêchage suit l'examen.
 */
function periodesDe(
  nature: Categorie["kind"],
  periodes: readonly PeriodeBareme[],
): readonly PeriodeBareme[] {
  if (nature === "remedial") return [];
  if (nature === "exam") {
    return periodes.filter((p) => p.parent_period_id === null);
  }
  const parents = new Set(periodes.map((p) => p.parent_period_id));
  return periodes.filter((p) => !parents.has(p.id));
}

/** Un champ par période : vide, elle garde le maximum commun. */
function MaximaParPeriode({
  categories,
  periodes,
  utilises,
}: {
  categories: Categorie[];
  periodes: readonly PeriodeBareme[];
  utilises: Bareme["used_maxima"];
}) {
  const maxima = useWatch<Valeurs, "maxima">({ name: "maxima" });
  return categories.map((categorie) => {
    const concernees = periodesDe(categorie.kind, periodes);
    if (concernees.length === 0) return null;
    return (
      <fieldset key={categorie.id} className="flex flex-col gap-3">
        <legend className="pb-1 text-small font-medium">
          {categorie.name}
        </legend>
        <div className="grid grid-cols-2 gap-3">
          {concernees.map((periode) => {
            const utilise = utilises.some(
              (u) =>
                u.category_id === categorie.id && u.period_id === periode.id,
            );
            return (
              <ChampTexte
                key={periode.id}
                nom={`propres.${categorie.id}.${periode.id}`}
                libelle={periode.name}
                inputMode="decimal"
                facultatif
                placeholder={maxima[categorie.id] || undefined}
                desactive={utilise}
                aide={utilise ? "Des notes y sont publiées." : undefined}
              />
            );
          })}
        </div>
      </fieldset>
    );
  });
}

/** Maxima proposés : le premier de chaque nature porte tout le modèle. */
function maximaProposes(
  categories: Categorie[],
  modele: ModeleMaxima,
): Record<string, string> {
  const { continu, examen } = MODELES[modele];
  const parts: Record<string, string> = {
    continuous: continu,
    exam: examen,
    remedial: examen,
  };
  const vues = new Set<string>();
  return Object.fromEntries(
    categories.map((categorie) => {
      const premiere = !vues.has(categorie.kind);
      vues.add(categorie.kind);
      return [categorie.id, premiere ? (parts[categorie.kind] ?? "") : ""];
    }),
  );
}

function FormulaireBareme({
  bareme,
  categories,
  periodes,
  grades,
  matieres,
  anneeId,
  surFin,
}: {
  bareme?: Bareme;
  categories: Categorie[];
  periodes: readonly PeriodeBareme[];
  grades: GradeNotation[];
  matieres: Reference[];
  anneeId: string;
  surFin: () => void;
}) {
  const verrouille = bareme?.locked ?? false;
  const avaitDesPropres =
    bareme?.categories.some((c) => c.period_maxima.length > 0) ?? false;
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      grade_id: bareme?.grade.id ?? "",
      section_id: bareme?.section?.id ?? "",
      subject_id: bareme?.subject?.id ?? "",
      maxima_scheme: bareme?.maxima_scheme ?? "10_10_20_40",
      maxima: bareme
        ? Object.fromEntries(
            categories.map((c) => [
              c.id,
              enChamp(
                bareme.categories.find((m) => m.category_id === c.id)
                  ?.max_score,
              ),
            ]),
          )
        : maximaProposes(categories, "10_10_20_40"),
      par_periode: avaitDesPropres,
      propres: Object.fromEntries(
        categories.map((c) => [
          c.id,
          Object.fromEntries(
            periodesDe(c.kind, periodes).map((p) => [
              p.id,
              enChamp(
                bareme?.categories
                  .find((m) => m.category_id === c.id)
                  ?.period_maxima.find((propre) => propre.period_id === p.id)
                  ?.max_score,
              ),
            ]),
          ),
        ]),
      ),
      pass_threshold: enChamp(bareme?.pass_threshold ?? "50"),
      absence_rule: bareme?.absence_rule ?? "",
      remedial_enabled: bareme?.remedial_enabled ?? false,
      remedial_rule: bareme?.remedial_rule ?? "best",
      remedial_max_percentage: enChamp(bareme?.remedial_max_percentage),
      active: bareme?.active ?? true,
    } satisfies Valeurs,
  });
  const enregistrer = useEcriture<z.output<typeof schema>, Bareme>({
    methode: bareme ? "PUT" : "POST",
    chemin: bareme
      ? `/assessment/schemes/${bareme.id}`
      : "/assessment/schemes",
    corps: ({ maxima, propres, par_periode, ...saisie }) => ({
      ...saisie,
      section_id: saisie.section_id || null,
      subject_id: saisie.subject_id || null,
      remedial_max_percentage:
        saisie.remedial_enabled && saisie.remedial_max_percentage
          ? enDecimal(saisie.remedial_max_percentage)
          : null,
      categories: categories
        .filter((c) => saisie.remedial_enabled || c.kind !== "remedial")
        .map((c) => ({
          category_id: c.id,
          max_score: enDecimal(maxima[c.id] ?? ""),
          // Le barème qui n'en a jamais eu n'en parle pas ; sans le calendrier, le
          // formulaire ne les montre pas : le serveur garde alors ceux qu'il a.
          ...(periodes.length > 0 && (par_periode || avaitDesPropres)
            ? {
                period_maxima: par_periode
                  ? Object.entries(propres[c.id] ?? {})
                      .filter(([, texte]) => texte.trim() !== "")
                      .map(([period_id, texte]) => ({
                        period_id,
                        max_score: enDecimal(texte),
                      }))
                  : [],
              }
            : {}),
        }))
        .filter((c) => c.max_score !== ""),
      academic_year_id: anneeId,
      version: bareme?.version,
    }),
    invalide: ["/assessment"],
    succes: "Barème enregistré.",
    apresSucces: surFin,
  });

  const [gradeId, repechage, modele, parPeriode] = useWatch({
    control: formulaire.control,
    name: ["grade_id", "remedial_enabled", "maxima_scheme", "par_periode"],
  });
  const gradeChoisi = grades.find((g) => g.id === gradeId);
  const { setValue } = formulaire;
  const precedent = React.useRef(modele);
  // Choisir un modèle remplit ses maxima ; « Personnalisé » les laisse.
  React.useEffect(() => {
    if (precedent.current === modele) return;
    precedent.current = modele;
    if (modele === "custom") return;
    for (const [id, valeur] of Object.entries(
      maximaProposes(categories, modele as ModeleMaxima),
    )) {
      setValue(`maxima.${id}`, valeur);
    }
  }, [modele, categories, setValue]);

  async function envoyer(valeurs: z.output<typeof schema>) {
    // Chaque maximum saisi doit être un nombre ; l'API contrôle les sommes.
    let valide = true;
    const controler = (
      champ: `maxima.${string}` | `propres.${string}.${string}`,
      texte: string,
    ) => {
      if (texte.trim() === "") return;
      const lu = maximum.safeParse(texte);
      if (lu.success && Number(lu.data) > 0) return;
      valide = false;
      formulaire.setError(champ, {
        type: "saisie",
        message: "Indiquez un maximum supérieur à zéro.",
      });
    };
    for (const categorie of categories) {
      controler(
        `maxima.${categorie.id}`,
        valeurs.maxima[categorie.id] ?? "",
      );
      if (!valeurs.par_periode) continue;
      for (const [periode, texte] of Object.entries(
        valeurs.propres[categorie.id] ?? {},
      )) {
        controler(`propres.${categorie.id}.${periode}`, texte);
      }
    }
    if (valide) await enregistrer.mutateAsync(valeurs);
  }

  return (
    <Formulaire formulaire={formulaire} surEnvoi={envoyer}>
      {verrouille ? (
        <Alerte titre="Des notes publiées dépendent de ce barème.">
          Ses maxima, son seuil et ses règles ne changent plus. Restent
          possibles : activer le repêchage, et régler le maximum d&apos;une
          période qui n&apos;a pas encore de note publiée.
        </Alerte>
      ) : null}
      <ChampChoix
        nom="grade_id"
        libelle="Grade"
        desactive={verrouille}
        options={grades.map((g) => ({ valeur: g.id, libelle: g.name }))}
      />
      {gradeChoisi && gradeChoisi.sections.length > 0 ? (
        <ChampChoix
          nom="section_id"
          libelle="Section"
          facultatif
          desactive={verrouille}
          optionVide="Toutes les sections"
          invite="Toutes les sections"
          options={gradeChoisi.sections.map((s) => ({
            valeur: s.id,
            libelle: s.name,
          }))}
        />
      ) : null}
      <ChampChoix
        nom="subject_id"
        libelle="Matière"
        facultatif
        desactive={verrouille}
        optionVide="Toutes les matières"
        invite="Toutes les matières"
        aide="Une matière précise prime sur la règle générale du grade."
        options={matieres.map((m) => ({ valeur: m.id, libelle: m.name }))}
      />
      <ChampSegmente
        nom="maxima_scheme"
        libelle="Maxima du bulletin"
        desactive={verrouille}
        aide="Travaux journaliers d'une période / examen."
        segments={Object.entries(MODELES).map(([valeur, m]) => ({
          valeur,
          libelle: m.libelle,
        }))}
      />
      <fieldset className="flex flex-col gap-4">
        <legend className="sr-only">Maximum de chaque catégorie</legend>
        {categories
          .filter((c) => repechage || c.kind !== "remedial")
          .map((categorie) => (
            <ChampTexte
              key={categorie.id}
              nom={`maxima.${categorie.id}`}
              libelle={`Maximum, ${categorie.name}`}
              inputMode="decimal"
              facultatif={categorie.kind !== "remedial"}
              desactive={verrouille && categorie.kind !== "remedial"}
              className="max-w-60"
              aide={
                categorie.kind === "remedial"
                  ? "Le même que l'examen, qu'il remplace."
                  : undefined
              }
            />
          ))}
      </fieldset>
      {periodes.length > 1 ? (
        <ChampInterrupteur
          nom="par_periode"
          libelle="Un maximum différent selon la période"
          aide="Par exemple, des travaux sur 10 en première période et sur 20 en seconde."
        />
      ) : null}
      {parPeriode ? (
        <MaximaParPeriode
          categories={categories}
          periodes={periodes}
          utilises={bareme?.used_maxima ?? []}
        />
      ) : null}
      <ChampTexte
        nom="pass_threshold"
        libelle="Seuil de réussite d'un cours (%)"
        inputMode="decimal"
        desactive={verrouille}
        className="max-w-60"
      />
      <ChampChoix
        nom="absence_rule"
        libelle="Élève absent à une évaluation"
        desactive={verrouille}
        invite="Choisir la règle de l'école"
        aide="Une note manquante, elle, est toujours signalée et jamais comptée zéro."
        options={[
          {
            valeur: "exclude",
            libelle: "L'évaluation ne compte pas pour lui",
          },
          { valeur: "zero", libelle: "L'absence compte zéro" },
        ]}
      />
      <ChampInterrupteur
        nom="remedial_enabled"
        libelle="Repêchage"
        aide="Désactivé, aucune colonne de repêchage n'apparaît au bulletin."
      />
      {repechage ? (
        <>
          <ChampTexte
            nom="remedial_max_percentage"
            libelle="Ouvert en dessous de (%)"
            facultatif
            inputMode="decimal"
            aide="Pourcentage de l'élève dans le cours, avant repêchage. Vide : ouvert à tous."
          />
          <ChampChoix
            nom="remedial_rule"
            libelle="Note retenue après repêchage"
            options={[
              {
                valeur: "best",
                libelle: "La meilleure, entre l'examen et le repêchage",
              },
              { valeur: "replace", libelle: "Toujours celle du repêchage" },
            ]}
          />
        </>
      ) : null}
      {bareme && !verrouille ? (
        <ChampInterrupteur nom="active" libelle="Barème actif" />
      ) : null}
      <ActionsFormulaire
        libelle="Enregistrer le barème"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

function CopieBareme({
  bareme,
  grades,
  pris,
  surFin,
}: {
  bareme: Bareme;
  grades: GradeNotation[];
  /** Grades qui ont déjà leur barème général. */
  pris: Set<string>;
  surFin: () => void;
}) {
  const [choisis, setChoisis] = React.useState<ReadonlySet<string>>(new Set());
  const copier = useEcriture<string[], Liste<Bareme>>({
    chemin: `/assessment/schemes/${bareme.id}/duplicate`,
    corps: (ids) => ({ grade_ids: ids }),
    invalide: ["/assessment"],
    succes: ({ items }) =>
      items.length > 1
        ? `Barème appliqué à ${items.length} grades.`
        : "Barème appliqué.",
    apresSucces: surFin,
  });
  const libres = grades.filter((g) => !pris.has(g.id));
  if (libres.length === 0) {
    return (
      <p className="text-small text-texte-2">
        Tous les autres grades ont déjà leur barème.
      </p>
    );
  }
  return (
    <form
      className="flex flex-col gap-5"
      onSubmit={(evenement) => {
        evenement.preventDefault();
        if (choisis.size > 0) copier.mutate([...choisis]);
      }}
    >
      {copier.error ? (
        <AlerteErreur
          titre={copier.error.message}
          details={copier.error.details}
          requestId={copier.error.requestId}
        />
      ) : null}
      <fieldset className="flex flex-col gap-3">
        <legend className="pb-3 text-small text-texte-2">
          Les mêmes maxima, seuil et règles s&apos;appliqueront aux grades
          choisis. Chacun restera modifiable à part.
        </legend>
        {libres.map((grade) => (
          <label
            key={grade.id}
            className="flex items-center gap-3 text-small text-texte-1"
          >
            <Checkbox
              checked={choisis.has(grade.id)}
              onCheckedChange={(coche) =>
                setChoisis((avant) => {
                  const apres = new Set(avant);
                  if (coche === true) apres.add(grade.id);
                  else apres.delete(grade.id);
                  return apres;
                })
              }
            />
            {grade.name}
          </label>
        ))}
      </fieldset>
      <div className="flex justify-end gap-3">
        <Button type="button" variant="secondary" onClick={surFin}>
          Annuler
        </Button>
        <Button
          type="submit"
          loading={copier.isPending}
          disabled={choisis.size === 0}
        >
          Appliquer le barème
        </Button>
      </div>
    </form>
  );
}

/** « Travaux journaliers 10 (Période 2 : 20) · Examen 20 ». */
function maximaDe(
  bareme: Bareme,
  periodes: readonly PeriodeBareme[],
): string {
  return bareme.categories
    .map((c) => {
      const propres = c.period_maxima.map(({ period_id, max_score }) => {
        const nom = periodes.find((p) => p.id === period_id)?.name;
        return `${nom ?? "une période"} : ${formatDecimal(max_score)}`;
      });
      const suite = propres.length > 0 ? ` (${propres.join(", ")})` : "";
      return `${c.name} ${formatDecimal(c.max_score)}${suite}`;
    })
    .join(" · ");
}

export function EcranBaremes({
  anneeId,
  modifiable,
}: {
  anneeId: string;
  modifiable: boolean;
}) {
  const baremes = useLecture<Liste<Bareme>>("/assessment/schemes", {
    parametres: { year_id: anneeId },
  });
  const categories = useLecture<Liste<Categorie>>("/assessment/categories", {
    parametres: { year_id: anneeId },
  });
  const matieres = useLecture<Liste<Reference & { active?: boolean }>>(
    modifiable ? "/academics/subjects" : null,
  );
  const calendrier = useLecture<{ periods: PeriodeBareme[] }>(
    `/academics/years/${anneeId}`,
  );
  const periodes = calendrier.data?.periods ?? [];
  const { grades } = useGrades();
  const [edition, setEdition] = React.useState<Bareme | "nouveau" | null>(null);
  const [copie, setCopie] = React.useState<Bareme | null>(null);
  const actives = (categories.data?.items ?? []).filter((c) => c.active);
  const fermer = () => setEdition(null);
  const pris = new Set(
    (baremes.data?.items ?? [])
      .filter((b) => b.section === null && b.subject === null)
      .map((b) => b.grade.id),
  );
  const ajouter =
    modifiable && actives.length > 0 ? (
      <Button onClick={() => setEdition("nouveau")}>
        <Plus aria-hidden="true" className="size-4.5" />
        Ajouter un barème
      </Button>
    ) : null;

  return (
    <>
      <EtatLecture
        lecture={baremes}
        titreErreur="Les barèmes n'ont pas pu être chargés."
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            title="Aucun barème pour cette année."
            description={
              categories.isSuccess && actives.length === 0
                ? "Créez d'abord les catégories d'évaluation."
                : "Sans barème, les enseignants ne peuvent pas créer d'évaluation : chaque note doit pouvoir être ramenée au bulletin."
            }
            action={ajouter ?? undefined}
          />
        }
      >
        {({ items }) => (
          <div className="flex flex-col gap-3">
            {ajouter ? <div className="flex justify-end">{ajouter}</div> : null}
            <Tableau
              legende="Barèmes"
              lignes={items}
              cle={(b) => b.id}
              colonnes={[
                {
                  cle: "portee",
                  titre: "Grade",
                  rendu: (b) => b.grade.name,
                },
                {
                  cle: "precision",
                  titre: "S'applique à",
                  rendu: (b) =>
                    [b.section?.name, b.subject?.name]
                      .filter(Boolean)
                      .join(", ") || "Tout le grade",
                },
                {
                  cle: "maxima",
                  titre: "Maxima",
                  rendu: (b) => maximaDe(b, periodes),
                },
                {
                  cle: "seuil",
                  titre: "Seuil",
                  alignement: "droite",
                  mobile: "precision",
                  rendu: (b) => `${formatDecimal(b.pass_threshold)} %`,
                },
                {
                  cle: "absence",
                  titre: "Absence",
                  secondaire: true,
                  mobile: "precision",
                  rendu: (b) =>
                    b.absence_rule === "zero" ? "Compte zéro" : "Ne compte pas",
                },
                {
                  cle: "etat",
                  titre: "État",
                  mobile: "valeur",
                  rendu: (b) =>
                    !b.active ? (
                      "Désactivé"
                    ) : b.locked ? (
                      <Statut ton="info" icone={Lock}>
                        Utilisé
                      </Statut>
                    ) : (
                      "Actif"
                    ),
                },
              ]}
              actions={
                modifiable
                  ? (b) => (
                      <MenuActions
                        libelle={`Actions pour le barème de ${b.grade.name}`}
                        actions={[
                          {
                            libelle: "Modifier",
                            icone: Pencil,
                            surChoix: () => setEdition(b),
                          },
                          b.section === null &&
                            b.subject === null && {
                              libelle: "Appliquer à d'autres grades",
                              icone: Copy,
                              surChoix: () => setCopie(b),
                            },
                        ]}
                      />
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
            edition === "nouveau" ? "Ajouter un barème" : "Modifier le barème"
          }
        >
          {edition !== null ? (
            <FormulaireBareme
              // Les champs par période naissent avec le calendrier.
              key={`${edition === "nouveau" ? "nouveau" : edition.id}-${periodes.length}`}
              bareme={edition === "nouveau" ? undefined : edition}
              categories={actives}
              periodes={periodes}
              grades={grades}
              matieres={(matieres.data?.items ?? []).filter(
                (m) => m.active !== false,
              )}
              anneeId={anneeId}
              surFin={fermer}
            />
          ) : null}
        </SheetContent>
      </Sheet>
      <Sheet
        open={copie !== null}
        onOpenChange={(ouvert) => !ouvert && setCopie(null)}
      >
        <SheetContent
          titre="Appliquer à d'autres grades"
          description={copie ? `Barème de ${copie.grade.name}` : undefined}
        >
          {copie ? (
            <CopieBareme
              bareme={copie}
              grades={grades}
              pris={pris}
              surFin={() => setCopie(null)}
            />
          ) : null}
        </SheetContent>
      </Sheet>
    </>
  );
}
