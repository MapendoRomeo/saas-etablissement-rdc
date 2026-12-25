"use client";

/**
 * Échéancier accordé à une famille (US-13-06) : le reste à payer d'une facture,
 * réparti sur des dates choisies avec elle. Le retirer rend à la facture les
 * dates prévues à son émission.
 */

import * as React from "react";
import { useFieldArray, useFormContext, useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampDate,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  dateRequise,
  montantRequis,
  useFormulaire,
} from "@/components/formulaire";
import { DateField } from "@/components/patterns/date-field";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture } from "@/lib/api/requetes";
import {
  aujourdhui,
  enSaisie,
  enUniteMineure,
  formatMontant,
  type Currency,
} from "@/lib/format";
import { useFactureVue } from "@/features/finance/facture-vue";
import type { FactureDetaillee } from "@/features/finance/types";

const ECHEANCES_MIN = 2;
const ECHEANCES_MAX = 24;
const NOMBRES = Array.from(
  { length: ECHEANCES_MAX - ECHEANCES_MIN + 1 },
  (_, rang) => rang + ECHEANCES_MIN,
);

const motif = (message: string) =>
  z.string().trim().min(5, message).max(500, "500 caractères au maximum.");

/** Même jour, `nombre` mois plus tard ; le dernier du mois si ce jour y manque. */
export function dansDesMois(date: string, nombre: number): string {
  const depart = new Date(`${date}T00:00:00Z`);
  const mois = depart.getUTCMonth() + nombre;
  const dernier = new Date(Date.UTC(depart.getUTCFullYear(), mois + 1, 0));
  return new Date(
    Date.UTC(
      depart.getUTCFullYear(),
      mois,
      Math.min(depart.getUTCDate(), dernier.getUTCDate()),
    ),
  )
    .toISOString()
    .slice(0, 10);
}

/** Parts égales ; ce qui ne se divise pas va sur la première. */
export function partsEgales(solde: number, nombre: number): number[] {
  const part = Math.floor(solde / nombre);
  return Array.from({ length: nombre }, (_, rang) =>
    rang === 0 ? solde - part * (nombre - 1) : part,
  );
}

type Entree = {
  installments: { due_date: string; amount: string }[];
  reason: string;
};
type Sortie = {
  installments: { due_date: string; amount: number }[];
  reason: string;
};

function schemaEcheancier(
  solde: number,
  devise: Currency,
): z.ZodType<Sortie, Entree> {
  return z
    .object({
      installments: z.array(
        z.object({
          due_date: dateRequise(),
          amount: montantRequis(devise),
        }),
      ),
      reason: motif("Expliquez cet accord en quelques mots."),
    })
    .superRefine(({ installments }, contexte) => {
      const signaler = (rang: number, champ: string, message: string) =>
        contexte.addIssue({
          code: "custom",
          path: ["installments", rang, champ],
          message,
        });
      const limite = dansDesMois(aujourdhui(), 36);
      installments.forEach(({ due_date }, rang) => {
        const precedente = installments[rang - 1];
        if (!precedente && due_date < aujourdhui()) {
          signaler(rang, "due_date", "Cette date est déjà passée.");
        } else if (precedente && due_date <= precedente.due_date) {
          signaler(rang, "due_date", "Cette date doit suivre la précédente.");
        } else if (due_date > limite) {
          signaler(rang, "due_date", "Cette date est à plus de trois ans.");
        }
      });
      const total = installments.reduce((somme, { amount }) => somme + amount, 0);
      if (total !== solde) {
        signaler(
          installments.length - 1,
          "amount",
          `Le total des échéances doit être de ${formatMontant(solde, devise)}.`,
        );
      }
    });
}

function proposer(facture: FactureDetaillee, nombre: number, premiere: string) {
  return partsEgales(facture.balance_minor, nombre).map((part, rang) => ({
    due_date: premiere ? dansDesMois(premiere, rang) : "",
    amount: enSaisie(part, facture.currency),
  }));
}

/** Ce qu'il reste à placer pendant la saisie : jamais plus que la dette. */
function ResteARepartir({ facture }: { facture: FactureDetaillee }) {
  const { control } = useFormContext<Entree>();
  const echeances = useWatch({ control, name: "installments" });
  const { balance_minor: solde, currency: devise } = facture;
  const montant = (mineur: number) => formatMontant(mineur, devise);
  const ecart = echeances.reduce(
    (reste, { amount }) => reste - (enUniteMineure(amount, devise) ?? 0),
    solde,
  );
  return (
    <p
      role="status"
      className="rounded-lg bg-structure px-4 py-3 text-small font-semibold tabular"
    >
      {ecart === 0
        ? `Tout est réparti : ${montant(solde)}.`
        : ecart > 0
          ? `Il reste ${montant(ecart)} à répartir sur ${montant(solde)}.`
          : `${montant(-ecart)} de trop : il reste ${montant(solde)} à payer.`}
    </p>
  );
}

function ListeEcheances({ facture }: { facture: FactureDetaillee }) {
  const { control } = useFormContext<Entree>();
  const { fields, replace } = useFieldArray({ control, name: "installments" });
  const echeances = useWatch({ control, name: "installments" });
  const id = React.useId();
  const premiere = echeances[0]?.due_date ?? "";
  return (
    <>
      <div className="grid gap-4 md:grid-cols-2">
        <FormField id={`${id}nombre`} label="Nombre d'échéances">
          {(controle) => (
            <Select
              value={String(fields.length)}
              onValueChange={(nombre) =>
                replace(proposer(facture, Number(nombre), premiere))
              }
            >
              <SelectTrigger {...controle}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {NOMBRES.map((nombre) => (
                  <SelectItem key={nombre} value={String(nombre)}>
                    {nombre}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        </FormField>
        <FormField
          id={`${id}premiere`}
          label="Première date"
          help="Les suivantes se placent de mois en mois."
        >
          <DateField
            value={premiere}
            min={aujourdhui()}
            // Une date à moitié saisie se lit vide : les suivantes attendent. La
            // première reste telle que tapée : l'an 2 y précède l'an 2027.
            onChange={({ target: { value: date } }) =>
              replace(
                echeances.map(({ due_date, amount }, rang) => ({
                  due_date:
                    rang === 0 ? date : date ? dansDesMois(date, rang) : due_date,
                  amount,
                })),
              )
            }
          />
        </FormField>
      </div>
      <div className="flex flex-col gap-4">
        {fields.map((ligne, rang) => (
          <fieldset key={ligne.id} className="grid grid-cols-2 gap-3 md:gap-4">
            <legend className="sr-only">Échéance {rang + 1}</legend>
            <ChampDate
              nom={`installments.${rang}.due_date`}
              libelle={`Échéance ${rang + 1}`}
            />
            <ChampTexte
              nom={`installments.${rang}.amount`}
              libelle={`Montant (${facture.currency})`}
              inputMode="decimal"
            />
          </fieldset>
        ))}
      </div>
      <ResteARepartir facture={facture} />
    </>
  );
}

function FormulaireEcheancier({
  facture: ouverte,
  surFin,
}: {
  facture: FactureDetaillee;
  surFin: () => void;
}) {
  const { facture, ecrire } = useFactureVue(
    ouverte,
    "Vérifiez les dates et les montants, puis validez de nouveau.",
  );
  const formulaire = useFormulaire({
    schema: schemaEcheancier(facture.balance_minor, facture.currency),
    valeurs: {
      installments: proposer(ouverte, 3, dansDesMois(aujourdhui(), 1)),
      reason: "",
    },
  });
  const accorder = useEcriture<Sortie, FactureDetaillee>({
    chemin: `/finance/invoices/${facture.id}/payment-plan`,
    corps: ({ installments, reason }) => ({
      installments: installments.map(({ due_date, amount }) => ({
        due_date,
        amount_minor: amount,
      })),
      reason,
      version: facture.version,
    }),
    idempotente: true,
    invalide: ["/finance"],
    succes: "Échéancier accordé.",
    apresSucces: surFin,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={(saisie) => ecrire(() => accorder.mutateAsync(saisie))}
    >
      <ListeEcheances facture={facture} />
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        aide="La famille le lira avec l'échéancier."
        lignes={3}
        maxLength={500}
      />
      <ActionsFormulaire
        libelle="Accorder l'échéancier"
        libelleEnCours="Enregistrement…"
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}

const schemaRetrait = z.object({
  reason: motif("Expliquez ce retrait en quelques mots."),
});

function FormulaireRetrait({
  facture: ouverte,
  surFin,
}: {
  facture: FactureDetaillee;
  surFin: () => void;
}) {
  const { facture, ecrire } = useFactureVue(
    ouverte,
    "Vérifiez ses échéances, puis validez de nouveau.",
  );
  const formulaire = useFormulaire({
    schema: schemaRetrait,
    valeurs: { reason: "" },
  });
  const retirer = useEcriture<{ reason: string }, FactureDetaillee>({
    methode: "DELETE",
    chemin: `/finance/invoices/${facture.id}/payment-plan`,
    corps: ({ reason }) => ({ reason, version: facture.version }),
    invalide: ["/finance"],
    succes: "Échéancier retiré.",
    apresSucces: surFin,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={(saisie) => ecrire(() => retirer.mutateAsync(saisie))}
    >
      <ChampZoneTexte
        nom="reason"
        libelle="Motif du retrait"
        lignes={3}
        maxLength={500}
      />
      <ActionsFormulaire
        libelle="Retirer l'échéancier"
        libelleEnCours="Enregistrement…"
      >
        <Button variant="secondary" onClick={surFin}>
          Garder l&apos;échéancier
        </Button>
      </ActionsFormulaire>
    </Formulaire>
  );
}

export type PanneauEcheancier = "accorder" | "retirer" | null;

/** Accorder, changer ou retirer les dates d'une facture encore due. */
export function ActionsEcheancier({
  facture,
  ouvert,
  surOuverture,
}: {
  facture: FactureDetaillee;
  ouvert: PanneauEcheancier;
  surOuverture: (panneau: PanneauEcheancier) => void;
}) {
  const fermer = () => surOuverture(null);
  const accorde = Boolean(facture.payment_plan);
  const reste = formatMontant(facture.balance_minor, facture.currency);
  return (
    <>
      <Button variant="secondary" onClick={() => surOuverture("accorder")}>
        {accorde ? "Changer les dates" : "Accorder un échéancier"}
      </Button>
      {accorde ? (
        <Button variant="danger" onClick={() => surOuverture("retirer")}>
          Retirer l&apos;échéancier
        </Button>
      ) : null}
      <Sheet open={ouvert === "accorder"} onOpenChange={(etat) => !etat && fermer()}>
        <SheetContent
          titre={accorde ? "Changer l'échéancier" : "Accorder un échéancier"}
          description={`Il reste ${reste} à payer sur la facture ${facture.number} de ${facture.student.display_name}. ${accorde ? "Ces dates remplaceront celles déjà accordées." : "Ces dates remplaceront celles des frais, et la famille sera prévenue."}`}
        >
          <FormulaireEcheancier facture={facture} surFin={fermer} />
        </SheetContent>
      </Sheet>
      <Dialog open={ouvert === "retirer"} onOpenChange={(etat) => !etat && fermer()}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Retirer cet échéancier ?</DialogTitle>
            <DialogDescription>
              La facture {facture.number} se réglera de nouveau aux dates prévues
              à son émission. Une date déjà passée comptera comme un retard. La
              famille de {facture.student.display_name} sera prévenue.
            </DialogDescription>
          </DialogHeader>
          <FormulaireRetrait facture={facture} surFin={fermer} />
        </DialogContent>
      </Dialog>
    </>
  );
}
