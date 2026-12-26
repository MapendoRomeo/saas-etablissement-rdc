"use client";

/**
 * Ce que l'école décide pour toutes ses classes : comment elles se nomment
 * (FR-ACD-007) et ce qui se passe quand l'une est pleine (FR-ACD-008).
 */

import * as React from "react";
import { ArrowRight } from "lucide-react";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampCase,
  ChampChoix,
  ChampSegmente,
  Formulaire,
  useFormulaire,
} from "@/components/formulaire";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  composerNom,
  rangAnnee,
  type Morceau,
  type MorceauAnnee,
  type MorceauSection,
  type ReglesClasses,
  type Separateur,
} from "@/features/academic/nom-classe";
import {
  compter,
  gradesDe,
  type Grade,
  type Structure,
} from "@/features/academic/types";
import { VersionPerimee } from "@/features/academic/version-perimee";
import { useEcriture, useLecture } from "@/lib/api/requetes";

const CHEMIN = "/academics/class-settings";

const CAPACITE = {
  warn: {
    choix: "Avertir",
    texte: "L'application avertit ; la personne qui inscrit peut confirmer.",
  },
  block: {
    choix: "Refuser",
    texte: "L'inscription est refusée, y compris pour la direction.",
  },
} as const;

type Exemple = {
  annee: { name: string; code: string };
  section: { name: string; code: string } | null;
};

/** De quoi montrer un nom : une année de l'école, avec sa section si elle en a une. */
function exempleDe(structure: Structure, grade: Grade): Exemple {
  return {
    annee: grade,
    section:
      structure.sections.find(({ id }) => grade.section_ids.includes(id)) ??
      null,
  };
}

function exemplesDe(structure: Structure): {
  avec: Exemple | null;
  sans: Exemple | null;
} {
  const grades = gradesDe(structure).filter(({ ouvert }) => ouvert);
  const avec = grades.find(({ section_ids }) => section_ids.length > 0);
  const sans = grades.find(({ section_ids }) => section_ids.length === 0);
  return {
    avec: avec ? exempleDe(structure, avec) : null,
    sans: sans ? exempleDe(structure, sans) : null,
  };
}

/** Une ligne : la règle en vigueur, et de quoi la changer. */
function Ligne({
  titre,
  bouton,
  surModification,
  children,
}: {
  titre: string;
  bouton: string;
  surModification: () => void;
  children: React.ReactNode;
}) {
  return (
    <div className="flex min-h-14 flex-wrap items-center gap-x-4 gap-y-1 border-b border-separateur py-2.5 last:border-b-0">
      <dt className="shrink-0 text-small text-texte-2 max-md:w-full md:w-45">
        {titre}
      </dt>
      <dd className="min-w-0 flex-1 text-small font-medium break-words">
        {children}
      </dd>
      <dd className="shrink-0">
        <Button
          variant="ghost"
          size="sm"
          aria-label={bouton}
          onClick={surModification}
        >
          Modifier
        </Button>
      </dd>
    </div>
  );
}

export function SectionReglesClasses({ structure }: { structure: Structure }) {
  const lecture = useLecture<ReglesClasses>(CHEMIN);
  const [edition, setEdition] = React.useState<"nom" | "places" | null>(null);
  const fermer = () => setEdition(null);
  const { avec, sans } = exemplesDe(structure);
  const exemple = avec ?? sans;
  if (!exemple) return null;
  return (
    <SectionPage
      titre="Règles des classes"
      aide="Elles valent pour toutes les classes de l'école."
    >
      <EtatLecture
        lecture={lecture}
        titreErreur="Les règles des classes n'ont pas pu être chargées."
        chargement={
          <SkeletonTable rows={2} columns={2} label="Chargement des règles…" />
        }
      >
        {(regles) => (
          <>
            <dl className="flex flex-col">
              <Ligne
                titre="Nom d'une classe"
                bouton="Modifier le nom des classes"
                surModification={() => setEdition("nom")}
              >
                {composerNom(regles, { ...exemple, parallele: "A" })}
              </Ligne>
              <Ligne
                titre="Classe pleine"
                bouton="Modifier la règle des classes pleines"
                surModification={() => setEdition("places")}
              >
                {CAPACITE[regles.capacity_policy].texte}
              </Ligne>
            </dl>
            <Sheet
              open={edition !== null}
              onOpenChange={(ouvert) => {
                if (!ouvert) fermer();
              }}
            >
              {edition === "nom" ? (
                <SheetContent titre="Nom des classes">
                  <FormulaireNom
                    key={regles.version}
                    regles={regles}
                    avec={avec}
                    sans={sans}
                    surFin={fermer}
                  />
                </SheetContent>
              ) : edition === "places" ? (
                <SheetContent titre="Quand une classe est pleine">
                  <FormulaireCapacite
                    key={regles.version}
                    regles={regles}
                    surFin={fermer}
                  />
                </SheetContent>
              ) : null}
            </Sheet>
          </>
        )}
      </EtatLecture>
    </SectionPage>
  );
}

// --- Classe pleine ----------------------------------------------------------

const schemaCapacite = z.object({ capacity_policy: z.enum(["warn", "block"]) });

function FormulaireCapacite({
  regles,
  surFin,
}: {
  regles: ReglesClasses;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaCapacite,
    valeurs: { capacity_policy: regles.capacity_policy },
  });
  const choix = useWatch({
    control: formulaire.control,
    name: "capacity_policy",
  });
  const enregistrer = useEcriture<
    z.output<typeof schemaCapacite>,
    ReglesClasses
  >({
    methode: "PUT",
    chemin: CHEMIN,
    corps: ({ capacity_policy }) => ({
      name_parts: regles.name_parts,
      name_separator: regles.name_separator,
      capacity_policy,
      version: regles.version,
    }),
    invalide: [CHEMIN],
    succes: "Règle enregistrée.",
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <VersionPerimee erreur={enregistrer.error} />
      <ChampSegmente
        nom="capacity_policy"
        libelle="Inscrire un élève de trop"
        segments={(["warn", "block"] as const).map((valeur) => ({
          valeur,
          libelle: CAPACITE[valeur].choix,
        }))}
        aide={CAPACITE[choix].texte}
      />
      <p className="text-small text-texte-2">
        Une classe sans capacité indiquée n&apos;est jamais pleine. La capacité
        se règle dans la fiche de chaque classe.
      </p>
      <ActionsFormulaire libelle="Enregistrer la règle" surAnnulation={surFin} />
    </Formulaire>
  );
}

// --- Nom --------------------------------------------------------------------

type Role = "annee" | "section" | "parallele";

const ORDRES: readonly (readonly Role[])[] = [
  ["annee", "section", "parallele"],
  ["annee", "parallele", "section"],
  ["section", "annee", "parallele"],
  ["section", "parallele", "annee"],
  ["parallele", "annee", "section"],
  ["parallele", "section", "annee"],
];
/** Sans la section, il ne reste que deux ordres. */
const ORDRES_SANS_SECTION = ["annee-section-parallele", "parallele-section-annee"];

const cleOrdre = (ordre: readonly Role[]) => ordre.join("-");

function morceauxDe(saisie: {
  annee: string;
  section: string;
  ordre: string;
}): Morceau[] {
  return saisie.ordre.split("-").flatMap((role): Morceau[] => {
    if (role === "annee") return [saisie.annee as MorceauAnnee];
    if (role === "parallele") return ["parallel"];
    return saisie.section ? [saisie.section as MorceauSection] : [];
  });
}

/** Le modèle enregistré, dans les champs du formulaire. */
function valeursDe({ name_parts: morceaux, name_separator }: ReglesClasses) {
  const roles = morceaux.map((morceau): Role => {
    if (morceau === "parallel") return "parallele";
    return morceau === "section" || morceau === "section_code"
      ? "section"
      : "annee";
  });
  const place = (role: Role) => roles.indexOf(role);
  const ordre =
    place("section") >= 0
      ? cleOrdre(roles)
      : place("annee") < place("parallele")
        ? ORDRES_SANS_SECTION[0]!
        : ORDRES_SANS_SECTION[1]!;
  return {
    annee: morceaux[place("annee")] ?? "grade",
    section: morceaux[place("section")] ?? "",
    ordre,
    separateur: name_separator as string,
    renommer: "non" as const,
    choisis: false,
  };
}

const schemaNom = z.object({
  annee: z.string(),
  section: z.string(),
  ordre: z.string(),
  separateur: z.string(),
  renommer: z.enum(["non", "oui"]),
  choisis: z.boolean(),
});
type SaisieNom = z.output<typeof schemaNom>;

type ApercuNoms = {
  items: {
    id: string;
    year_name: string;
    current: string;
    proposed: string;
    custom_name: boolean;
  }[];
  examples: string[];
};

function FormulaireNom({
  regles,
  avec,
  sans,
  surFin,
}: {
  regles: ReglesClasses;
  /** Une année d'études avec section, et une sans. */
  avec: Exemple | null;
  sans: Exemple | null;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaNom,
    valeurs: valeursDe(regles),
  });
  const { control, setValue } = formulaire;
  const [annee, section, ordre, separateur, renommer, choisis] = useWatch({
    control,
    name: ["annee", "section", "ordre", "separateur", "renommer", "choisis"],
  });
  const sectionDite = avec !== null && section !== "";
  React.useEffect(() => {
    if (!sectionDite && !ORDRES_SANS_SECTION.includes(ordre)) {
      const roles = ordre.split("-");
      const anneeDabord = roles.indexOf("annee") < roles.indexOf("parallele");
      setValue("ordre", ORDRES_SANS_SECTION[anneeDabord ? 0 : 1]!);
    }
  }, [sectionDite, ordre, setValue]);

  const parts = morceauxDe({ annee, section, ordre });
  const apercu = useLecture<ApercuNoms>(`${CHEMIN}/preview`, {
    parametres: { parts: parts.join(","), separator: separateur },
    garderPrecedent: true,
  });
  const aLaMain = apercu.data?.items.filter((classe) => classe.custom_name) ?? [];

  const enregistrer = useEcriture<
    SaisieNom,
    ReglesClasses & { renamed: number }
  >({
    methode: "PUT",
    chemin: CHEMIN,
    corps: (saisie) => ({
      name_parts: morceauxDe(saisie),
      name_separator: saisie.separateur,
      capacity_policy: regles.capacity_policy,
      rename:
        saisie.renommer === "non" ? "none" : saisie.choisis ? "all" : "automatic",
      version: regles.version,
    }),
    // Le nom d'une classe se lit partout : tout est relu.
    invalide: [
      "/academics",
      "/enrollments",
      "/students",
      "/staff",
      "/timetable",
      "/finance",
      "/attendance",
    ],
    succes: ({ renamed }) =>
      renamed > 0
        ? `Modèle enregistré, ${compter(renamed, "classe renommée", "classes renommées")}.`
        : "Modèle enregistré.",
    apresSucces: surFin,
  });

  const exemple = (avec ?? sans)!;
  const nommer = (ordreEssaye: string, separateurEssaye = separateur) =>
    composerNom(
      {
        name_parts: morceauxDe({ annee, section, ordre: ordreEssaye }),
        name_separator: separateurEssaye as Separateur,
      },
      { ...exemple, parallele: "A" },
    );
  const rangs = [avec, sans].flatMap((e) => (e ? [e.annee] : []));
  const optionsAnnee = [
    {
      valeur: "grade",
      libelle:
        avec && sans
          ? `Selon la section : ${rangAnnee(avec.annee.name)}, ou ${sans.annee.name} sans section`
          : avec
            ? `Selon la section : ${rangAnnee(avec.annee.name)}, ou ${avec.annee.name} sans section`
            : `Nom complet : ${exemple.annee.name}`,
    },
    // Sans section dans l'école, le nom complet est déjà le choix du dessus.
    ...(avec || annee === "grade_full"
      ? [
          {
            valeur: "grade_full",
            libelle: `Toujours le nom complet : ${exemple.annee.name}`,
          },
        ]
      : []),
    {
      valeur: "grade_short",
      libelle: `Toujours court : ${rangs.map(({ name }) => rangAnnee(name)).join(", ")}`,
    },
    {
      valeur: "grade_code",
      libelle: `Abréviation : ${rangs.map(({ code }) => code).join(", ")}`,
    },
  ];

  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={enregistrer.mutateAsync}
      correspondances={{ name_parts: "annee" }}
    >
      <VersionPerimee erreur={enregistrer.error} />
      <p
        aria-live="polite"
        className="rounded-xl bg-structure px-5 py-4 text-heading font-semibold break-words"
      >
        <span className="sr-only">Exemple : </span>
        {nommer(ordre)}
      </p>
      <ChampChoix nom="annee" libelle="Année d'études" options={optionsAnnee} />
      {avec?.section ? (
        <ChampChoix
          nom="section"
          libelle="Section"
          invite="Ne pas l'écrire"
          optionVide="Ne pas l'écrire"
          facultatif
          options={[
            { valeur: "section", libelle: `Nom : ${avec.section.name}` },
            {
              valeur: "section_code",
              libelle: `Abréviation : ${avec.section.code}`,
            },
          ]}
        />
      ) : null}
      <ChampChoix
        nom="ordre"
        libelle="Ordre"
        aide="« A » est le parallèle de la classe."
        options={ORDRES.map(cleOrdre)
          .filter((cle) => sectionDite || ORDRES_SANS_SECTION.includes(cle))
          .map((cle) => ({
            valeur: cle,
            // Collés, les morceaux ne se distingueraient plus.
            libelle: nommer(cle, separateur === "none" ? "space" : separateur),
          }))}
      />
      <ChampSegmente
        nom="separateur"
        libelle="Entre les morceaux"
        segments={[
          { valeur: "space", libelle: "Espace" },
          { valeur: "dash", libelle: "Tiret" },
          { valeur: "none", libelle: "Rien" },
        ]}
      />
      <ChampSegmente
        nom="renommer"
        libelle="Classes déjà créées"
        aide={
          renommer === "oui"
            ? "Les classes des années clôturées gardent leur nom."
            : "Seules les prochaines classes suivront ce modèle."
        }
        segments={[
          { valeur: "non", libelle: "Garder leur nom" },
          { valeur: "oui", libelle: "Les renommer" },
        ]}
      />
      {renommer === "oui" && aLaMain.length > 0 ? (
        <ChampCase
          nom="choisis"
          libelle={`Renommer aussi ${compter(aLaMain.length, "classe nommée à la main", "classes nommées à la main")}`}
          aide="Sans cette case, un nom choisi à la main reste."
        />
      ) : null}
      <EtatLecture
        lecture={apercu}
        titreErreur="L'aperçu n'a pas pu être calculé."
        chargement={
          <SkeletonTable rows={3} columns={2} label="Calcul de l'aperçu…" />
        }
      >
        {(noms) => (
          <Apercu
            noms={noms}
            suivent={(classe) =>
              renommer === "oui" && (choisis || !classe.custom_name)
            }
          />
        )}
      </EtatLecture>
      <ActionsFormulaire
        libelle="Enregistrer le modèle"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

/** Au-delà, la liste se déplie : l'action reste sous les yeux. */
const APERCU_COURT = 6;

/** Ce que le modèle donne sur les classes de l'école, avant d'enregistrer. */
function Apercu({
  noms,
  suivent,
}: {
  noms: ApercuNoms;
  suivent: (classe: ApercuNoms["items"][number]) => boolean;
}) {
  const [tout, setTout] = React.useState(false);
  const id = React.useId();
  if (noms.items.length === 0) {
    return noms.examples.length > 0 ? (
      <p className="text-small text-texte-2">
        Vos premières classes s&apos;appelleront par exemple{" "}
        {noms.examples.join(", ")}.
      </p>
    ) : null;
  }
  const plusieursAnnees =
    new Set(noms.items.map(({ year_name }) => year_name)).size > 1;
  const visibles = tout ? noms.items : noms.items.slice(0, APERCU_COURT);
  const reste = noms.items.length - visibles.length;
  return (
    <section aria-labelledby={id} className="flex flex-col gap-2">
      <h3 id={id} className="text-small font-medium">
        Vos classes avec ce modèle
      </h3>
      <ul className="flex flex-col">
        {visibles.map((classe) => {
          const change = classe.current !== classe.proposed;
          const suit = suivent(classe);
          return (
            <li
              key={classe.id}
              className="flex flex-col gap-0.5 border-b border-separateur py-2 text-small last:border-b-0"
            >
              <span className="flex flex-wrap items-center gap-x-2">
                <span
                  className={
                    change && suit ? "text-texte-2 line-through" : "font-medium"
                  }
                >
                  {classe.current}
                </span>
                {change ? (
                  <>
                    <ArrowRight
                      aria-label={suit ? "devient" : "donnerait"}
                      role="img"
                      className="size-3.5 text-texte-3"
                    />
                    <span className={suit ? "font-medium" : "text-texte-2"}>
                      {classe.proposed}
                    </span>
                  </>
                ) : null}
              </span>
              {plusieursAnnees || classe.custom_name ? (
                <span className="text-caption text-texte-2">
                  {[
                    plusieursAnnees ? classe.year_name : null,
                    classe.custom_name
                      ? suit
                        ? "Nom choisi à la main, remplacé"
                        : "Nom choisi à la main"
                      : null,
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
              ) : null}
            </li>
          );
        })}
      </ul>
      {reste > 0 ? (
        <Button
          type="button"
          variant="ghost"
          className="self-start"
          onClick={() => setTout(true)}
        >
          {reste > 1 ? `Voir les ${reste} autres` : "Voir la dernière"}
        </Button>
      ) : null}
    </section>
  );
}
