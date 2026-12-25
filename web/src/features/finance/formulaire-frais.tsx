"use client";

/** Création et modification d'un frais : montant, élèves concernés, échéances. */

import * as React from "react";
import { Plus, Trash2 } from "lucide-react";
import { useRouter } from "next/navigation";
import {
  useFieldArray,
  useFormContext,
  useFormState,
  useWatch,
  type Control,
} from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampCase,
  ChampChoix,
  ChampDate,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  choixOptionnel,
  choixRequis,
  dateRequise,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import {
  enSaisie,
  enUniteMineure,
  formatMontant,
  type Currency,
} from "@/lib/format";
import { useAnnee, usePermissions } from "@/lib/session";
import { TYPES_FRAIS, pluriel } from "@/features/finance/affichage";
import { repartirEgalement } from "@/features/finance/repartition";
import { useStructure } from "@/features/finance/referentiels";
import type { Frais, TypeFrais } from "@/features/finance/types";

const RETOUR = "/configuration/finances";

const schema = z
  .object({
    name: texteRequis("Indiquez le nom du frais.", 120).refine(
      (nom) => nom.length >= 2,
      "Indiquez au moins 2 caractères.",
    ),
    code: z
      .string()
      .trim()
      .regex(
        /^[A-Za-z0-9_-]{1,20}$/,
        "1 à 20 lettres sans accent, chiffres ou tirets.",
      ),
    fee_type: choixRequis("Choisissez un type de frais."),
    currency: z.enum(["USD", "CDF"]),
    amount_minor: z.string(),
    mandatory: z.boolean(),
    applicabilities: z.array(
      z
        .object({
          grade_id: choixOptionnel(),
          section_id: choixOptionnel(),
          student_category_id: choixOptionnel(),
          campus_id: choixOptionnel(),
        })
        .refine((critere) => Object.values(critere).some(Boolean), {
          path: ["grade_id"],
          message: "Choisissez au moins un critère, ou retirez cette ligne.",
        }),
    ),
    installments: z
      .array(
        z.object({
          label: z.string().trim().max(80, "80 caractères au maximum."),
          due_date: dateRequise("Indiquez la date."),
          amount: z.string(),
        }),
      )
      .min(1, "Prévoyez au moins une échéance."),
  })
  .superRefine((frais, contexte) => {
    const total = enUniteMineure(frais.amount_minor, frais.currency);
    if (!total) {
      contexte.addIssue({
        code: "custom",
        path: ["amount_minor"],
        message: "Indiquez un montant valide dans cette devise.",
      });
    }
    const montants = frais.installments.map(({ amount }) =>
      enUniteMineure(amount, frais.currency),
    );
    montants.forEach((montant, rang) => {
      if (!montant) {
        contexte.addIssue({
          code: "custom",
          path: ["installments", rang, "amount"],
          message: "Indiquez un montant valide.",
        });
      }
    });
    const somme = montants.reduce<number>((s, montant) => s + (montant ?? 0), 0);
    if (total && montants.every(Boolean) && somme !== total) {
      const ecart = formatMontant(Math.abs(total - somme), frais.currency);
      contexte.addIssue({
        code: "custom",
        path: ["installments", montants.length - 1, "amount"],
        message:
          somme < total
            ? `Il manque ${ecart} pour atteindre le montant du frais.`
            : `Les échéances dépassent le montant du frais de ${ecart}.`,
      });
    }
  });

type Entree = z.input<typeof schema>;
type Sortie = z.output<typeof schema>;

const CRITERE_VIDE = {
  grade_id: "",
  section_id: "",
  student_category_id: "",
  campus_id: "",
};
const ECHEANCE_VIDE = { label: "", due_date: "", amount: "" };

function valeursInitiales(frais: Frais | null, devise: Currency): Entree {
  if (!frais) {
    return {
      name: "",
      code: "",
      fee_type: "",
      currency: devise,
      amount_minor: "",
      mandatory: true,
      applicabilities: [],
      installments: [ECHEANCE_VIDE],
    };
  }
  return {
    name: frais.name,
    code: frais.code,
    fee_type: frais.fee_type,
    currency: frais.currency,
    amount_minor: enSaisie(frais.amount_minor, frais.currency),
    mandatory: frais.mandatory,
    applicabilities: frais.applicabilities.map((critere) => ({
      grade_id: critere.grade?.id ?? "",
      section_id: critere.section?.id ?? "",
      student_category_id: critere.student_category?.id ?? "",
      campus_id: critere.campus?.id ?? "",
    })),
    installments: frais.installments.map((echeance) => ({
      label: echeance.label,
      due_date: echeance.due_date,
      amount: enSaisie(echeance.amount_minor, frais.currency),
    })),
  };
}

/** « Minerval annuel » → « MINERVAL-ANNUEL ». */
function codeDepuisNom(nom: string): string {
  return nom
    .normalize("NFD")
    .replace(/\p{M}/gu, "")
    .toUpperCase()
    .replace(/[^A-Z0-9]+/g, "-")
    .replace(/^-|-$/g, "")
    .slice(0, 20);
}

type Option = { valeur: string; libelle: string };

function useOptions(chemin: string | null): Option[] {
  const lecture = useLecture<{
    items: { id: string; name: string; active?: boolean }[];
  }>(chemin, { fraicheur: 5 * 60_000 });
  return (lecture.data?.items ?? [])
    .filter((element) => element.active !== false)
    .map(({ id, name }) => ({ valeur: id, libelle: name }));
}

function Criteres({ control }: { control: Control<Entree, unknown, Sortie> }) {
  const { peut } = usePermissions();
  const { fields, append, remove } = useFieldArray({
    control,
    name: "applicabilities",
  });
  const { grades, sections } = useStructure();
  const categories = useOptions(
    peut("student.read") ? "/students/categories" : null,
  );
  const campus = useOptions(
    peut("tenant.settings.read") ? "/school/campuses" : null,
  );
  const criteres = [
    { cle: "grade_id", libelle: "Grade", options: grades },
    { cle: "section_id", libelle: "Section", options: sections },
    {
      cle: "student_category_id",
      libelle: "Catégorie d'élèves",
      options: categories,
    },
    { cle: "campus_id", libelle: "Campus", options: campus },
  ].filter(({ options }) => options.length > 0);
  return (
    <SectionPage
      titre="Élèves concernés"
      aide={
        fields.length === 0
          ? "Sans critère, le frais concerne tous les élèves de l'établissement."
          : "Un élève est concerné s'il remplit tous les critères d'une ligne."
      }
    >
      {fields.map((ligne, rang) => (
        <fieldset
          key={ligne.id}
          className="flex items-end gap-2 border-b border-separateur pb-4 last:border-b-0"
        >
          <legend className="sr-only">Ligne de critères {rang + 1}</legend>
          <div className="grid flex-1 gap-4 md:grid-cols-2">
            {criteres.map(({ cle, libelle, options }) => (
              <ChampChoix
                key={cle}
                nom={`applicabilities.${rang}.${cle}`}
                libelle={libelle}
                facultatif
                invite="Tous"
                optionVide="Tous"
                options={options}
              />
            ))}
          </div>
          <Button
            variant="ghost"
            size="icone"
            aria-label={`Retirer la ligne de critères ${rang + 1}`}
            onClick={() => remove(rang)}
          >
            <Trash2 aria-hidden="true" className="size-4.5" />
          </Button>
        </fieldset>
      ))}
      {criteres.length > 0 ? (
        <Button
          variant="secondary"
          className="self-start"
          onClick={() => append(CRITERE_VIDE)}
        >
          <Plus aria-hidden="true" className="size-4.5" />
          {fields.length === 0
            ? "Limiter à certains élèves"
            : "Ajouter une ligne"}
        </Button>
      ) : null}
    </SectionPage>
  );
}

/*
 * Les composants ci-dessous observent chacun leurs champs : une frappe ne
 * redessine que ce qui en dépend, pas tout le formulaire.
 */
const useFrais = () => useFormContext<Entree, unknown, Sortie>();

/** Le code suit le nom tant que personne ne l'a saisi. */
function CodeAutomatique() {
  const { control, setValue } = useFrais();
  const nom = useWatch({ control, name: "name" });
  const { dirtyFields } = useFormState({ control, name: "code" });
  const saisi = dirtyFields.code === true;
  React.useEffect(() => {
    if (!saisi) setValue("code", codeDepuisNom(nom));
  }, [nom, saisi, setValue]);
  return null;
}

/** Une échéance unique vaut toujours tout le montant. */
function EcheanceUnique() {
  const { control, setValue } = useFrais();
  const montant = useWatch({ control, name: "amount_minor" });
  React.useEffect(() => {
    setValue("installments.0.amount", montant);
  }, [montant, setValue]);
  return null;
}

function BoutonRepartition() {
  const { control, getValues, setValue, formState } = useFrais();
  const [montant, devise] = useWatch({
    control,
    name: ["amount_minor", "currency"],
  });
  const total = enUniteMineure(montant, devise);
  if (!total) return null;
  const { isSubmitted } = formState;
  const repartir = () =>
    repartirEgalement(total, getValues("installments").length).forEach(
      (part, rang) =>
        setValue(`installments.${rang}.amount`, enSaisie(part, devise), {
          shouldValidate: isSubmitted,
        }),
    );
  return (
    <Button variant="ghost" size="sm" onClick={repartir}>
      Répartir en parts égales
    </Button>
  );
}

function SommeEcheances() {
  const { control } = useFrais();
  const [montant, devise, echeances] = useWatch({
    control,
    name: ["amount_minor", "currency", "installments"],
  });
  const total = enUniteMineure(montant, devise);
  if (!total) return null;
  const somme = echeances.reduce(
    (s, echeance) => s + (enUniteMineure(echeance.amount, devise) ?? 0),
    0,
  );
  return (
    <p role="status" className="text-small text-texte-2 tabular">
      {formatMontant(somme, devise)} répartis sur{" "}
      {formatMontant(total, devise)}
    </p>
  );
}

function Echeances({
  control,
}: {
  control: Control<Entree, unknown, Sortie>;
}) {
  const { fields, append, remove } = useFieldArray({
    control,
    name: "installments",
  });
  const devise = useWatch({ control, name: "currency" });
  return (
    <SectionPage
      titre="Échéances"
      aide="Leur somme égale le montant du frais. Une remise se répartit ensuite dans les mêmes proportions."
      actions={fields.length > 1 ? <BoutonRepartition /> : null}
    >
      {fields.length === 1 ? <EcheanceUnique /> : null}
      {fields.map((ligne, rang) => (
        <fieldset key={ligne.id} className="flex items-end gap-2">
          <legend className="sr-only">Échéance {rang + 1}</legend>
          <div className="grid flex-1 gap-4 md:grid-cols-3">
            <ChampTexte
              nom={`installments.${rang}.label`}
              libelle="Libellé"
              facultatif
              maxLength={80}
              placeholder={
                fields.length === 1 ? "Paiement unique" : `Échéance ${rang + 1}`
              }
            />
            <ChampDate
              nom={`installments.${rang}.due_date`}
              libelle="Au plus tard le"
            />
            <ChampTexte
              nom={`installments.${rang}.amount`}
              libelle={`Montant (${devise})`}
              inputMode="decimal"
            />
          </div>
          <Button
            variant="ghost"
            size="icone"
            aria-label={`Retirer l'échéance ${rang + 1}`}
            disabled={fields.length === 1}
            onClick={() => remove(rang)}
          >
            <Trash2 aria-hidden="true" className="size-4.5" />
          </Button>
        </fieldset>
      ))}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <Button
          variant="secondary"
          disabled={fields.length >= 24}
          onClick={() => append(ECHEANCE_VIDE)}
        >
          <Plus aria-hidden="true" className="size-4.5" />
          Ajouter une échéance
        </Button>
        <SommeEcheances />
      </div>
    </SectionPage>
  );
}

function FormulaireFrais({
  frais,
  anneeId,
  devise,
}: {
  frais: Frais | null;
  anneeId: string;
  devise: Currency;
}) {
  const router = useRouter();
  const formulaire = useFormulaire({
    schema,
    valeurs: valeursInitiales(frais, devise),
  });
  const enregistrer = useEcriture<Sortie, Frais>({
    methode: frais ? "PUT" : "POST",
    chemin: frais ? `/finance/fees/${frais.id}` : "/finance/fees",
    corps: (saisie) => ({
      ...saisie,
      year_id: anneeId,
      version: frais?.version,
      amount_minor: enUniteMineure(saisie.amount_minor, saisie.currency),
      installments: saisie.installments.map(({ label, due_date, amount }) => ({
        label: label || null,
        due_date,
        amount_minor: enUniteMineure(amount, saisie.currency),
      })),
    }),
    invalide: ["/finance/fees"],
    succes: frais ? "Frais modifié." : "Frais ajouté.",
    apresSucces: () => router.push(RETOUR),
  });

  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={enregistrer.mutateAsync}
      className="max-w-formulaire gap-8"
    >
      {frais?.invoiced_count ? (
        <Alerte titre="Frais déjà facturé">
          {pluriel(frais.invoiced_count, "facture")}{" "}
          {frais.invoiced_count > 1 ? "utilisent" : "utilise"} ce frais et ne{" "}
          {frais.invoiced_count > 1 ? "changeront" : "changera"} pas. Vos
          modifications s&apos;appliqueront aux prochaines factures.
        </Alerte>
      ) : null}
      {frais ? null : <CodeAutomatique />}
      <SectionPage titre="Frais">
        <ChampTexte
          nom="name"
          libelle="Nom"
          aide="Tel qu'il apparaîtra sur les factures, par exemple « Minerval annuel »."
          maxLength={120}
        />
        <RangeeChamps>
          <ChampChoix
            nom="fee_type"
            libelle="Type"
            options={(Object.keys(TYPES_FRAIS) as TypeFrais[]).map((type) => ({
              valeur: type,
              libelle: TYPES_FRAIS[type],
            }))}
          />
          <ChampTexte nom="code" libelle="Code" maxLength={20} />
        </RangeeChamps>
        <RangeeChamps>
          <ChampTexte
            nom="amount_minor"
            libelle="Montant par élève"
            inputMode="decimal"
          />
          <ChampChoix
            nom="currency"
            libelle="Devise"
            options={[
              { valeur: "USD", libelle: "Dollars (USD)" },
              { valeur: "CDF", libelle: "Francs congolais (CDF)" },
            ]}
          />
        </RangeeChamps>
        <ChampCase
          nom="mandatory"
          libelle="Frais obligatoire"
          aide="Proposé d'office à la facturation. Un frais facultatif (transport, cantine) se choisit au cas par cas."
        />
      </SectionPage>
      <Criteres control={formulaire.control} />
      <Echeances control={formulaire.control} />
      <ActionsFormulaire
        libelle={frais ? "Enregistrer le frais" : "Ajouter le frais"}
        surAnnulation={() => router.push(RETOUR)}
      />
    </Formulaire>
  );
}

export function NouveauFrais() {
  const { annee, lectureSeule } = useAnnee();
  const { peut } = usePermissions();
  if (!annee || lectureSeule || !peut("fee.manage")) {
    return (
      <Alerte titre="Ajout indisponible">
        {peut("fee.manage")
          ? "Un frais s'ajoute à une année scolaire ouverte."
          : "Votre rôle ne permet pas de modifier la grille des frais."}
      </Alerte>
    );
  }
  return <FormulaireFrais frais={null} anneeId={annee.id} devise="USD" />;
}

export function ModifierFrais({ id }: { id: string }) {
  const { annee } = useAnnee();
  const { peut } = usePermissions();
  const lecture = useLecture<{ items: Frais[] }>(
    annee ? "/finance/fees" : null,
    { parametres: { year_id: annee?.id } },
  );
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Ce frais n'a pas pu être chargé."
    >
      {({ items }) => {
        const frais = items.find((element) => element.id === id);
        if (!frais || !annee || !peut("fee.manage")) {
          return (
            <Alerte titre="Modification indisponible">
              {frais
                ? "Votre rôle ne permet pas de modifier la grille des frais."
                : "Ce frais n'existe pas dans l'année affichée."}
            </Alerte>
          );
        }
        return (
          <FormulaireFrais
            key={frais.version}
            frais={frais}
            anneeId={annee.id}
            devise={frais.currency}
          />
        );
      }}
    </EtatLecture>
  );
}
