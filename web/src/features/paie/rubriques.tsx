"use client";

/** Catalogue des rubriques de paie (US-14-01) et application aux contrats. */

import * as React from "react";
import { CalendarCheck, Pencil, Plus, Power } from "lucide-react";
import { toast } from "sonner";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampCase,
  ChampChoix,
  ChampDate,
  ChampSegmente,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  choixRequis,
  dateRequise,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { SOUS_LE_NOM, Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  AvisSansTauxLegal,
  NATURES,
  PastilleNature,
  texteMontant,
  texteTaux,
} from "@/features/paie/affichage";
import { ChampPiece, pieceOptionnelle } from "@/features/paie/piece";
import type {
  ModeCalcul,
  NatureRubrique,
  Rubrique,
} from "@/features/paie/types";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import {
  aujourdhui,
  enSaisie,
  enUniteMineure,
  parseLocalizedNumber,
  type Currency,
} from "@/lib/format";
import { usePermissions, useSession } from "@/lib/session";

export const OPTIONS_DEVISE = [
  { valeur: "USD", libelle: "Dollar (USD)" },
  { valeur: "CDF", libelle: "Franc congolais (CDF)" },
] as const;

/** « 5 % du brut », « 30,00 USD », « 5,00 USD par heure », ou à préciser. */
export function texteCalcul(rubrique: {
  kind: NatureRubrique;
  calculation_type: ModeCalcul;
  base: "base_salary" | "gross";
  taux: string | null;
  montant: number | null;
  devise: Currency | null;
  unite?: string | null;
  masque?: boolean;
}): string {
  const assiette = rubrique.base === "gross" ? "du brut" : "du salaire de base";
  if (rubrique.calculation_type === "percentage") {
    return rubrique.taux
      ? `${texteTaux(rubrique.taux)} ${assiette}`
      : `Pourcentage ${assiette}, à préciser`;
  }
  if (rubrique.calculation_type === "per_unit") {
    return rubrique.montant !== null && rubrique.devise
      ? `${texteMontant(rubrique.montant, rubrique.devise)} par ${rubrique.unite}`
      : `Prix par ${rubrique.unite}, masqué`;
  }
  if (rubrique.montant !== null && rubrique.devise) {
    return texteMontant(rubrique.montant, rubrique.devise);
  }
  return rubrique.masque ? "Montant fixe, masqué" : "Montant fixe, à préciser";
}

const pourcentageFacultatif = z
  .string()
  .refine((saisie) => {
    if (saisie.trim() === "") return true;
    const taux = parseLocalizedNumber(saisie);
    return taux !== null && taux > 0 && taux <= 100;
  }, "Indiquez un pourcentage supérieur à 0 et de 100 au plus.")
  .transform((saisie) => saisie.replace(/\s/g, "").replace(",", ".") || null);

/** Valeur d'une rubrique : pourcentage, ou montant dans une devise. */
export const champsValeur = {
  percentage: pourcentageFacultatif,
  amount: z.string(),
  currency: z.enum(["USD", "CDF"]),
};

const schemaRubrique = z
  .object({
    code: texteRequis("Indiquez un code court.", 20),
    name: texteRequis("Indiquez le libellé affiché sur la fiche.", 80),
    kind: choixRequis("Choisissez la nature."),
    calculation_type: choixRequis("Choisissez le mode de calcul."),
    base: z.string(),
    ...champsValeur,
    unit_label: z.string().trim().max(20, "20 caractères au maximum."),
    mandatory: z.boolean(),
  })
  .superRefine((saisie, contexte) => {
    const aLUnite = saisie.calculation_type === "per_unit";
    if (
      (aLUnite ||
        (saisie.calculation_type === "fixed" && saisie.amount.trim() !== "")) &&
      !enUniteMineure(saisie.amount, saisie.currency)
    ) {
      contexte.addIssue({
        code: "custom",
        path: ["amount"],
        message: "Indiquez un montant valide dans cette devise.",
      });
    }
    if (aLUnite && saisie.unit_label === "") {
      contexte.addIssue({
        code: "custom",
        path: ["unit_label"],
        message: "Indiquez l'unité comptée : heure, jour, vacation.",
      });
    }
  });

type SaisieRubrique = z.output<typeof schemaRubrique>;

function corpsRubrique(saisie: SaisieRubrique, existante?: Rubrique) {
  const enPourcentage = saisie.calculation_type === "percentage";
  const aLUnite = saisie.calculation_type === "per_unit";
  const montant = enPourcentage
    ? null
    : enUniteMineure(saisie.amount, saisie.currency);
  return {
    code: saisie.code,
    name: saisie.name,
    kind: saisie.kind,
    calculation_type: saisie.calculation_type,
    base:
      enPourcentage && saisie.kind !== "earning" ? saisie.base : "base_salary",
    default_percentage: enPourcentage ? saisie.percentage : null,
    default_amount_minor: montant,
    currency: montant ? saisie.currency : null,
    unit_label: aLUnite ? saisie.unit_label : null,
    mandatory: saisie.mandatory && !aLUnite,
    sequence: existante?.sequence,
    active: existante?.active,
    version: existante?.version,
  };
}

function FormulaireRubrique({
  rubrique,
  surFermeture,
}: {
  rubrique?: Rubrique;
  surFermeture: () => void;
}) {
  const { tenant } = useSession();
  const formulaire = useFormulaire({
    schema: schemaRubrique,
    valeurs: {
      code: rubrique?.code ?? "",
      name: rubrique?.name ?? "",
      kind: rubrique?.kind ?? "",
      calculation_type: rubrique?.calculation_type ?? "percentage",
      base: rubrique?.base ?? "base_salary",
      percentage: rubrique?.default_percentage?.replace(".", ",") ?? "",
      amount:
        rubrique?.default_amount_minor && rubrique.currency
          ? enSaisie(rubrique.default_amount_minor, rubrique.currency)
          : "",
      currency:
        rubrique?.currency ?? (tenant.base_currency as Currency) ?? "USD",
      unit_label: rubrique?.unit_label ?? "",
      mandatory: rubrique?.mandatory ?? false,
    },
  });
  const enregistrer = useEcriture<SaisieRubrique, Rubrique>({
    methode: rubrique ? "PUT" : "POST",
    chemin: rubrique
      ? `/payroll/components/${rubrique.id}`
      : "/payroll/components",
    corps: (saisie) => corpsRubrique(saisie, rubrique),
    invalide: ["/payroll/components"],
    succes: "Rubrique enregistrée.",
    apresSucces: surFermeture,
  });
  const [nature, calcul] = formulaire.watch(["kind", "calculation_type"]);
  const aLUnite = calcul === "per_unit";
  const figee = rubrique?.used ?? false;
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={enregistrer.mutateAsync}
      correspondances={{
        default_percentage: "percentage",
        default_amount_minor: "amount",
      }}
    >
      <RangeeChamps>
        <ChampTexte nom="name" libelle="Libellé" maxLength={80} />
        <ChampTexte
          nom="code"
          libelle="Code"
          aide="Lettres sans accent et chiffres."
          maxLength={20}
        />
      </RangeeChamps>
      <ChampChoix
        nom="kind"
        libelle="Nature"
        desactive={figee}
        aide={
          figee
            ? "La nature et le calcul d'une rubrique utilisée ne changent plus."
            : "Une contribution de l'employeur figure sur la fiche sans réduire le net."
        }
        options={(Object.keys(NATURES) as NatureRubrique[]).map((valeur) => ({
          valeur,
          libelle: NATURES[valeur],
        }))}
      />
      <ChampSegmente
        nom="calculation_type"
        libelle="Calcul"
        desactive={figee}
        segments={[
          { valeur: "percentage", libelle: "Pourcentage" },
          { valeur: "fixed", libelle: "Montant fixe" },
          { valeur: "per_unit", libelle: "À l'unité" },
        ]}
      />
      {aLUnite ? (
        <>
          <ChampTexte
            nom="unit_label"
            libelle="Unité comptée"
            desactive={figee}
            aide={
              figee
                ? "Des quantités sont déjà saisies dans cette unité : elle ne change plus."
                : "Au singulier : heure, jour, vacation. Le nombre se saisit chaque mois."
            }
            maxLength={20}
          />
          <RangeeChamps>
            <ChampTexte
              nom="amount"
              libelle="Prix d'une unité"
              inputMode="decimal"
            />
            <ChampChoix
              nom="currency"
              libelle="Devise"
              desactive={figee}
              options={OPTIONS_DEVISE}
            />
          </RangeeChamps>
        </>
      ) : calcul === "fixed" ? (
        <RangeeChamps>
          <ChampTexte
            nom="amount"
            libelle="Montant habituel"
            inputMode="decimal"
            facultatif
            aide="Il se verse en entier, même pour un mois incomplet."
          />
          <ChampChoix
            nom="currency"
            libelle="Devise"
            options={OPTIONS_DEVISE}
          />
        </RangeeChamps>
      ) : (
        <>
          {nature && nature !== "earning" ? (
            <ChampSegmente
              nom="base"
              libelle="Calculé sur"
              desactive={figee}
              segments={[
                { valeur: "base_salary", libelle: "Salaire de base" },
                { valeur: "gross", libelle: "Brut" },
              ]}
            />
          ) : null}
          <ChampTexte
            nom="percentage"
            libelle="Pourcentage habituel"
            inputMode="decimal"
            facultatif
            aide={
              nature === "earning"
                ? "Un gain se calcule sur le salaire de base."
                : "Indiquez le taux validé par votre comptable."
            }
          />
        </>
      )}
      {aLUnite ? null : (
        <ChampCase
          nom="mandatory"
          libelle="Obligatoire sur chaque contrat"
          aide="Le calcul signale les employés à qui elle manque."
        />
      )}
      {rubrique ? (
        <p className="text-small text-texte-2">
          {aLUnite
            ? "Un nouveau prix vaut pour les paies qui ne sont pas encore approuvées."
            : "Les contrats gardent leur valeur actuelle. Pour la changer partout, appliquez la rubrique à partir d'une date."}
        </p>
      ) : null}
      <ActionsFormulaire
        libelle="Enregistrer la rubrique"
        surAnnulation={surFermeture}
      />
    </Formulaire>
  );
}

const schemaApplication = z.object({
  effective_from: dateRequise("Indiquez la date d'effet."),
  ...champsValeur,
  reason: texteOptionnel(300),
  document_id: pieceOptionnelle(),
});

/** Une prime ou une retenue dit pourquoi (FR-HR-007) ; rend ce qui manque. */
export const motifExige = (
  nature: NatureRubrique,
  motif: string | null,
): string | null =>
  nature === "employer_contribution" || (motif ?? "").length >= 3
    ? null
    : nature === "earning"
      ? "Indiquez pourquoi cette prime est versée."
      : "Indiquez pourquoi cette retenue est faite.";

type ResultatApplication = {
  applied: number;
  unchanged: number;
  other_currency: number;
};

function phraseApplication(resultat: ResultatApplication): string {
  const phrases = [
    `${resultat.applied} contrat${resultat.applied > 1 ? "s" : ""} mis à jour`,
  ];
  if (resultat.unchanged > 0) phrases.push(`${resultat.unchanged} inchangés`);
  if (resultat.other_currency > 0) {
    phrases.push(`${resultat.other_currency} dans une autre devise`);
  }
  return `${phrases.join(", ")}.`;
}

function FormulaireApplication({
  rubrique,
  surFermeture,
}: {
  rubrique: Rubrique;
  surFermeture: () => void;
}) {
  const { tenant } = useSession();
  const fixe = rubrique.calculation_type === "fixed";
  const formulaire = useFormulaire({
    schema: schemaApplication,
    valeurs: {
      effective_from: `${aujourdhui().slice(0, 7)}-01`,
      percentage: rubrique.default_percentage?.replace(".", ",") ?? "",
      amount:
        rubrique.default_amount_minor && rubrique.currency
          ? enSaisie(rubrique.default_amount_minor, rubrique.currency)
          : "",
      currency:
        rubrique.currency ?? (tenant.base_currency as Currency) ?? "USD",
      reason: "",
      document_id: "",
    },
  });
  const appliquer = useEcriture<
    z.output<typeof schemaApplication>,
    ResultatApplication
  >({
    chemin: `/payroll/components/${rubrique.id}/apply`,
    corps: ({ percentage, amount, currency, ...saisie }) => ({
      ...saisie,
      ...(fixe
        ? { amount_minor: enUniteMineure(amount, currency), currency }
        : { percentage }),
    }),
    invalide: ["/payroll"],
    apresSucces: (resultat) => {
      toast.success(phraseApplication(resultat));
      surFermeture();
    },
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={async (saisie) => {
        const manque = motifExige(rubrique.kind, saisie.reason);
        if (manque) {
          formulaire.setError("reason", { message: manque });
          return;
        }
        await appliquer.mutateAsync(saisie);
      }}
      correspondances={{ amount_minor: "amount" }}
    >
      <p className="text-small text-texte-2">
        Tous les contrats actifs reçoivent cette valeur à partir de la date
        choisie. La valeur précédente se termine la veille et reste dans
        l&apos;historique.
      </p>
      <ChampDate nom="effective_from" libelle="À partir du" />
      {fixe ? (
        <RangeeChamps>
          <ChampTexte
            nom="amount"
            libelle="Montant"
            inputMode="decimal"
            aide="Seuls les contrats dans cette devise sont concernés."
          />
          <ChampChoix
            nom="currency"
            libelle="Devise"
            options={OPTIONS_DEVISE}
          />
        </RangeeChamps>
      ) : (
        <ChampTexte
          nom="percentage"
          libelle="Pourcentage"
          inputMode="decimal"
        />
      )}
      <ChampTexte
        nom="reason"
        libelle="Motif"
        aide="Il figure sur la fiche de paie."
        facultatif={rubrique.kind === "employer_contribution"}
        maxLength={300}
      />
      <ChampPiece
        aide="La décision qui vaut pour tous. Seules les personnes qui voient les salaires l'ouvrent."
        rangement={{ type: "school", id: null, titre: rubrique.name }}
        recherche={{ owner_type: "school" }}
      />
      <ActionsFormulaire
        libelle="Appliquer aux contrats"
        libelleEnCours="Application…"
        surAnnulation={surFermeture}
      />
    </Formulaire>
  );
}

type Edition =
  | { type: "creation" }
  | { type: "modification" | "application"; rubrique: Rubrique }
  | null;

export function OngletRubriques() {
  const { peut } = usePermissions();
  // Sans voir les montants, modifier une rubrique les effacerait.
  const gere = peut("salary.manage") && peut("salary.read");
  const [edition, setEdition] = React.useState<Edition>(null);
  const fermer = () => setEdition(null);
  const lecture = useLecture<{ items: Rubrique[]; amounts_visible: boolean }>(
    "/payroll/components",
  );
  const basculer = useEcriture<Rubrique, Rubrique>({
    methode: "PUT",
    chemin: ({ id }) => `/payroll/components/${id}`,
    corps: ({ active, ...rubrique }) => ({ ...rubrique, active: !active }),
    invalide: ["/payroll/components"],
    succes: ({ active }) =>
      active ? "Rubrique réactivée." : "Rubrique désactivée.",
  });
  const ajouter = (variante: "primary" | "secondary") =>
    gere ? (
      <Button
        variant={variante}
        onClick={() => setEdition({ type: "creation" })}
      >
        <Plus aria-hidden="true" className="size-4.5" />
        Ajouter une rubrique
      </Button>
    ) : null;

  return (
    <div className="flex flex-col gap-6">
      <AvisSansTauxLegal />
      <SectionPage titre="Rubriques de l'école" actions={ajouter("primary")}>
        {basculer.error ? (
          <p role="alert" className="text-small text-danger">
            {basculer.error.message}
          </p>
        ) : null}
        <EtatLecture
          lecture={lecture}
          titreErreur="Les rubriques n'ont pas pu être chargées."
          estVide={({ items }) => items.length === 0}
          vide={
            <EmptyState
              title="Aucune rubrique n'est encore définie."
              description="Sans rubrique, la paie verse le salaire de base et rien d'autre."
              action={ajouter("secondary")}
            />
          }
        >
          {({ items, amounts_visible }) => (
            <Tableau
              legende="Rubriques de paie"
              className={SOUS_LE_NOM}
              lignes={items}
              cle={(rubrique) => rubrique.id}
              colonnes={[
                {
                  cle: "name",
                  titre: "Rubrique",
                  rendu: (r) => (
                    <span className="flex items-center gap-3">
                      <PastilleNature nature={r.kind} />
                      <span className="flex min-w-0 flex-col">
                        <span className="font-semibold">{r.name}</span>
                        <span className="text-caption font-normal text-texte-3">
                          {r.code}
                        </span>
                      </span>
                    </span>
                  ),
                },
                {
                  cle: "kind",
                  titre: "Nature",
                  rendu: (r) => NATURES[r.kind],
                },
                {
                  cle: "value",
                  titre: "Calcul habituel",
                  rendu: (r) =>
                    texteCalcul({
                      ...r,
                      taux: r.default_percentage,
                      montant: r.default_amount_minor,
                      devise: r.currency,
                      unite: r.unit_label,
                      masque: !amounts_visible,
                    }),
                },
                {
                  cle: "contracts",
                  titre: "Contrats",
                  alignement: "droite",
                  mobile: "precision",
                  rendu: (r) => r.contract_count,
                },
                {
                  cle: "status",
                  titre: "État",
                  rendu: (r) =>
                    r.active ? (
                      <Statut>
                        {r.mandatory ? "Active, obligatoire" : "Active"}
                      </Statut>
                    ) : (
                      <Statut ton="neutral" icone={Power}>
                        Désactivée
                      </Statut>
                    ),
                },
              ]}
              actions={
                gere
                  ? (rubrique) => (
                      <MenuActions
                        libelle={`Actions sur ${rubrique.name}`}
                        actions={[
                          {
                            libelle: "Modifier",
                            icone: Pencil,
                            surChoix: () =>
                              setEdition({ type: "modification", rubrique }),
                          },
                          rubrique.active &&
                            rubrique.calculation_type !== "per_unit" && {
                            libelle: "Appliquer aux contrats…",
                            icone: CalendarCheck,
                            surChoix: () =>
                              setEdition({ type: "application", rubrique }),
                          },
                          {
                            libelle: rubrique.active
                              ? "Désactiver"
                              : "Réactiver",
                            icone: Power,
                            desactivee: basculer.isPending,
                            surChoix: () => basculer.mutate(rubrique),
                          },
                        ]}
                      />
                    )
                  : undefined
              }
            />
          )}
        </EtatLecture>
      </SectionPage>
      <Sheet
        open={edition !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
      >
        {edition?.type === "application" ? (
          <SheetContent titre={`Appliquer « ${edition.rubrique.name} »`}>
            <FormulaireApplication
              rubrique={edition.rubrique}
              surFermeture={fermer}
            />
          </SheetContent>
        ) : edition ? (
          <SheetContent
            titre={
              edition.type === "creation"
                ? "Ajouter une rubrique"
                : `Modifier « ${edition.rubrique.name} »`
            }
          >
            <FormulaireRubrique
              rubrique={
                edition.type === "modification" ? edition.rubrique : undefined
              }
              surFermeture={fermer}
            />
          </SheetContent>
        ) : null}
      </Sheet>
    </div>
  );
}
