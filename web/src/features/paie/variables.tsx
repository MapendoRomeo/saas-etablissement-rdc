"use client";

/**
 * Absences non payées et quantités d'un mois (US-14-02) : heures
 * supplémentaires, vacations, jours de prime. La paie du mois les reprend.
 */

import * as React from "react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { Lock, Pencil, Plus, Trash2 } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampRecherche,
  ChampSegmente,
  ChampTexte,
  Formulaire,
  choixRequis,
  texteOptionnel,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { FormField } from "@/components/patterns/form-field";
import { Initiales } from "@/components/patterns/initiales";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { texteQuantite } from "@/features/paie/affichage";
import { moisProposes } from "@/features/paie/cycles";
import { useVariables } from "@/features/paie/reprise";
import type {
  EmployePaye,
  Rubrique,
  Variable,
  VariablesDuMois,
} from "@/features/paie/types";
import { VersionPerimee } from "@/features/tenant/version-perimee";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { aujourdhui, parseLocalizedNumber } from "@/lib/format";
import { remplacerParametres } from "@/lib/navigation/url";

const quantitePositive = z
  .string()
  .refine((saisie) => {
    const quantite = parseLocalizedNumber(saisie);
    return quantite !== null && quantite > 0;
  }, "Indiquez un nombre supérieur à zéro.")
  .transform((saisie) => saisie.replace(/\s/g, "").replace(",", "."));

const elementDe = ({ component }: Variable) =>
  component?.name ?? "Absence non payée";

const uniteDe = ({ component }: Variable) => component?.unit_label ?? "jour";

/** Quantité et motif, communs à la saisie et à la modification. */
function ChampsQuantite({
  absence,
  unite,
}: {
  absence: boolean;
  /** Unité de la rubrique, une fois choisie. */
  unite?: string | null;
}) {
  return (
    <>
      <ChampTexte
        nom="quantity"
        libelle={
          absence
            ? "Jours non payés"
            : unite
              ? `Quantité (${unite})`
              : "Quantité"
        }
        inputMode="decimal"
        maxLength={9}
        aide={absence ? "0,5 pour une demi-journée." : undefined}
      />
      <ChampTexte
        nom="reason"
        libelle="Motif"
        aide={
          absence
            ? "Il reste ici : la fiche de paie n'indique que le nombre de jours."
            : "Il figure sur la fiche de paie."
        }
        facultatif
        maxLength={300}
      />
    </>
  );
}

const schemaSaisie = z
  .object({
    kind: z.enum(["absence", "quantity"]),
    employee_id: choixRequis("Choisissez l'employé."),
    component_id: z.string(),
    quantity: quantitePositive,
    reason: texteOptionnel(300),
  })
  .superRefine(({ kind, component_id }, contexte) => {
    if (kind === "quantity" && component_id === "") {
      contexte.addIssue({
        code: "custom",
        path: ["component_id"],
        message: "Choisissez ce qui est compté.",
      });
    }
  });

function FormulaireSaisie({
  mois,
  surFermeture,
}: {
  mois: string;
  surFermeture: () => void;
}) {
  const catalogue = useLecture<{ items: Rubrique[] }>("/payroll/components");
  const formulaire = useFormulaire({
    schema: schemaSaisie,
    valeurs: {
      kind: "absence",
      employee_id: "",
      component_id: "",
      quantity: "",
      reason: "",
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaSaisie>, Variable>({
    chemin: "/payroll/variables",
    corps: ({ component_id, ...saisie }) => ({
      ...saisie,
      month: mois,
      component_id: saisie.kind === "quantity" ? component_id : null,
    }),
    // Renvoyée après une coupure, une absence ne doit pas compter deux fois.
    idempotente: true,
    invalide: ["/payroll"],
    succes: ({ kind }) =>
      kind === "absence" ? "Absence enregistrée." : "Quantité enregistrée.",
    apresSucces: surFermeture,
  });
  const [nature, choisie] = formulaire.watch(["kind", "component_id"]);
  const rubriques = (catalogue.data?.items ?? []).filter(
    ({ active, calculation_type }) =>
      active && calculation_type === "per_unit",
  );
  const unite = rubriques.find(({ id }) => id === choisie)?.unit_label;
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <ChampSegmente
        nom="kind"
        libelle="À saisir"
        segments={[
          { valeur: "absence", libelle: "Absence non payée" },
          { valeur: "quantity", libelle: "Heures ou unités" },
        ]}
      />
      <ChampRecherche<EmployePaye>
        nom="employee_id"
        libelle="Employé"
        chemin="/payroll/employees"
        // Avec qui est parti ce mois-là : sa dernière paie a aussi des absences.
        parametres={{ month: mois }}
        cleDe={(e) => e.id}
        libelleDe={(e) => e.display_name}
        detailDe={(e) =>
          e.contract ? e.employee_number : "sans contrat actif"
        }
        invite="Rechercher un employé"
      />
      {nature === "quantity" ? (
        <ChampChoix
          nom="component_id"
          libelle="Rubrique"
          aide={
            catalogue.error
              ? catalogue.error.message
              : catalogue.data && rubriques.length === 0
                ? "Aucune rubrique à l'unité : ajoutez-en une dans l'onglet Rubriques."
                : "Son prix par unité vient de l'onglet Rubriques."
          }
          options={rubriques.map(({ id, name }) => ({
            valeur: id,
            libelle: name,
          }))}
        />
      ) : null}
      <ChampsQuantite absence={nature === "absence"} unite={unite} />
      <ActionsFormulaire
        libelle={
          nature === "absence"
            ? "Enregistrer l'absence"
            : "Enregistrer la quantité"
        }
        surAnnulation={surFermeture}
      />
    </Formulaire>
  );
}

const schemaModification = z.object({
  quantity: quantitePositive,
  reason: texteOptionnel(300),
});

function FormulaireModification({
  variable,
  relire,
  surFermeture,
}: {
  variable: Variable;
  relire: () => void;
  surFermeture: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaModification,
    valeurs: {
      quantity: variable.quantity.replace(".", ","),
      reason: variable.reason ?? "",
    },
  });
  const enregistrer = useEcriture<
    z.output<typeof schemaModification>,
    Variable
  >({
    methode: "PUT",
    chemin: `/payroll/variables/${variable.id}`,
    corps: (saisie) => ({ ...saisie, version: variable.version }),
    invalide: ["/payroll"],
    succes: "Modification enregistrée.",
    apresSucces: surFermeture,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <VersionPerimee erreur={enregistrer.error} surRechargement={relire} />
      <ChampsQuantite
        absence={variable.kind === "absence"}
        unite={variable.component?.unit_label}
      />
      <ActionsFormulaire
        libelle="Enregistrer"
        surAnnulation={surFermeture}
      />
    </Formulaire>
  );
}

/** Ce que devient une saisie quand la paie du mois est déjà avancée. */
const AVIS_CYCLE: Partial<
  Record<
    NonNullable<VariablesDuMois["run"]>["status"],
    { ton: "info" | "attention"; titre: string; texte: string }
  >
> = {
  calculated: {
    ton: "info",
    titre: "La paie de ce mois est déjà calculée",
    texte:
      "Si vous changez une ligne ici, recalculez le cycle : il ne peut pas être approuvé sans cela.",
  },
  approved: {
    ton: "attention",
    titre: "La paie de ce mois est approuvée",
    texte: "Elle attend son versement et ne reçoit plus ni absence ni heures.",
  },
  paid: {
    ton: "info",
    titre: "La paie de ce mois est versée",
    texte: "Ce que vous ajoutez maintenant sera réglé par un cycle correctif.",
  },
};

function AvisCycle({ run }: { run: NonNullable<VariablesDuMois["run"]> }) {
  const avis = AVIS_CYCLE[run.status];
  if (!avis) return null;
  return (
    <Alerte
      ton={avis.ton}
      titre={avis.titre}
      action={
        <Button asChild variant="secondary">
          <Link href={`/personnel/paie/${run.id}`}>Ouvrir le cycle</Link>
        </Button>
      }
    >
      {avis.texte}
    </Alerte>
  );
}

export function OngletVariables() {
  const recherche = useSearchParams();
  const [proposes] = React.useState(() => moisProposes(aujourdhui()));
  const demande = recherche.get("mois") ?? "";
  const mois = /^\d{4}-(0[1-9]|1[0-2])$/.test(demande)
    ? demande
    : proposes[1]!.valeur;
  // Un lien peut viser un mois plus ancien que ceux proposés.
  const options = proposes.some(({ valeur }) => valeur === mois)
    ? proposes
    : [...proposes, moisProposes(`${mois}-01`)[1]!];

  const lecture = useVariables(mois);
  const [saisie, setSaisie] = React.useState(false);
  const [ouverte, setOuverte] = React.useState<{
    id: string;
    geste: "modifier" | "retirer";
  } | null>(null);
  const fermer = () => setOuverte(null);
  // Relue dans la liste : une version périmée se rattrape sans fermer.
  const variable = lecture.data?.items.find(({ id }) => id === ouverte?.id);
  const retirer = useEcriture<Variable>({
    methode: "DELETE",
    chemin: ({ id, version }) => `/payroll/variables/${id}?version=${version}`,
    corps: () => undefined,
    invalide: ["/payroll"],
    succes: "Ligne retirée.",
    apresSucces: fermer,
  });
  const ouvrir = (id: string, geste: "modifier" | "retirer") => {
    retirer.reset();
    setOuverte({ id, geste });
  };
  const ajouter = (variante: "primary" | "secondary") =>
    lecture.data && lecture.data.run?.status !== "approved" ? (
      <Button variant={variante} onClick={() => setSaisie(true)}>
        <Plus aria-hidden="true" className="size-4.5" />
        Ajouter une absence ou des heures
      </Button>
    ) : null;

  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <FormField id="mois-variables" label="Mois" className="w-56">
          {(controle) => (
            <Select
              value={mois}
              onValueChange={(valeur) => remplacerParametres({ mois: valeur })}
            >
              <SelectTrigger {...controle}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {options.map(({ valeur, libelle }) => (
                  <SelectItem key={valeur} value={valeur}>
                    {libelle}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        </FormField>
        {ajouter("primary")}
      </div>
      {lecture.data?.run ? <AvisCycle run={lecture.data.run} /> : null}
      <EtatLecture
        lecture={lecture}
        titreErreur="Les absences et heures n'ont pas pu être chargées."
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            title="Rien n'est saisi pour ce mois."
            description="Sans absence ni heures, chacun reçoit le salaire et les rubriques de son contrat."
            action={ajouter("secondary")}
          />
        }
      >
        {({ items }) => (
          <Tableau
            legende="Absences et heures du mois"
            lignes={items}
            cle={(v) => v.id}
            colonnes={[
              {
                cle: "employee",
                titre: "Employé",
                rendu: (v) => (
                  <span className="flex items-center gap-3">
                    <Initiales nom={v.employee.display_name} />
                    <span className="font-semibold">
                      {v.employee.display_name}
                    </span>
                  </span>
                ),
              },
              { cle: "element", titre: "Élément", rendu: elementDe },
              {
                cle: "quantity",
                titre: "Quantité",
                alignement: "droite",
                mobile: "valeur",
                rendu: (v) => texteQuantite(v.quantity, uniteDe(v)),
              },
              {
                cle: "reason",
                titre: "Motif",
                secondaire: true,
                rendu: (v) => v.reason,
              },
              {
                cle: "locked",
                titre: "État",
                rendu: (v) =>
                  v.locked ? (
                    <Statut ton="neutral" icone={Lock}>
                      Reprise en paie
                    </Statut>
                  ) : (
                    <Statut>À reprendre</Statut>
                  ),
              },
            ]}
            actions={(v) =>
              v.locked ? null : (
                <MenuActions
                  libelle={`Actions sur ${elementDe(v)} de ${v.employee.display_name}`}
                  actions={[
                    {
                      libelle: "Modifier…",
                      icone: Pencil,
                      surChoix: () => ouvrir(v.id, "modifier"),
                    },
                    {
                      libelle: "Retirer…",
                      icone: Trash2,
                      destructive: true,
                      surChoix: () => ouvrir(v.id, "retirer"),
                    },
                  ]}
                />
              )
            }
          />
        )}
      </EtatLecture>
      <Sheet open={saisie} onOpenChange={setSaisie}>
        <SheetContent
          titre="Ajouter une absence ou des heures"
          description={options.find(({ valeur }) => valeur === mois)?.libelle}
        >
          <FormulaireSaisie mois={mois} surFermeture={() => setSaisie(false)} />
        </SheetContent>
      </Sheet>
      <Sheet
        open={ouverte?.geste === "modifier" && variable !== undefined}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
      >
        {variable ? (
          <SheetContent
            titre={elementDe(variable)}
            description={variable.employee.display_name}
          >
            <FormulaireModification
              key={variable.version}
              variable={variable}
              relire={() => void lecture.refetch()}
              surFermeture={fermer}
            />
          </SheetContent>
        ) : null}
      </Sheet>
      <ConfirmDialog
        open={ouverte?.geste === "retirer" && variable !== undefined}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
        title="Retirer cette ligne"
        description={
          variable
            ? `${variable.employee.display_name} : ${elementDe(variable)}, ${texteQuantite(variable.quantity, uniteDe(variable))}. La paie du mois ne la reprendra pas.`
            : null
        }
        confirmLabel="Retirer la ligne"
        loadingLabel="Retrait…"
        variant="destructive"
        loading={retirer.isPending}
        error={retirer.error?.message}
        onConfirm={() => {
          if (!variable) return;
          retirer.mutate(variable, {
            onError: ({ code }) => {
              if (code === "VERSION_CONFLICT") void lecture.refetch();
            },
          });
        }}
      />
    </div>
  );
}
