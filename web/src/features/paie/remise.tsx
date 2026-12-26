"use client";

/** Devise remise aux employés (FR-PAY-004, FR-PAY-008) : le choix, ce qu'il donne, et
 * ce qui est réellement parti. L'API calcule tout ; l'écran ne convertit rien. */

import * as React from "react";
import Link from "next/link";
import { useFormContext, useWatch } from "react-hook-form";
import { z } from "zod";
import { ChampChoix } from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import { phraseTaux } from "@/features/cash/affichage";
import { MontantPaie, texteMontant } from "@/features/paie/affichage";
import type {
  ApercuVersement,
  Montant,
  SommeRemise,
  TauxDeChange,
} from "@/features/paie/types";
import { useLecture } from "@/lib/api/requetes";
import { formatDate, type Currency } from "@/lib/format";

const NOMS: Record<Currency, string> = {
  USD: "Dollars américains (USD)",
  CDF: "Francs congolais (CDF)",
};

/** « 1 USD = 2 850 CDF, en vigueur le 24/12/2026 ». */
export const phraseTauxDate = (taux: TauxDeChange) =>
  `${phraseTaux(taux)}, en vigueur le ${formatDate(taux.effective_at)}`;

/** Valeur du champ tant que la somme et le taux ne sont pas affichés. */
const ATTENTE = "attente";

/** Taux que l'écran a montré, posé par `ChampDevise` ; aucun devient `null`. */
export const tauxAffiche = () =>
  z
    .string()
    .refine((id) => id !== ATTENTE, "Attendez la somme à remettre et son taux.")
    .transform((id) => id || null);

/** Une ligne « libellé, valeur » d'un récapitulatif. */
function Repere({
  libelle,
  children,
  fort = false,
}: {
  libelle: string;
  children: React.ReactNode;
  fort?: boolean;
}) {
  return (
    <div className="flex flex-wrap justify-between gap-x-4">
      <dt className="text-texte-2">{libelle}</dt>
      <dd className={fort ? "font-semibold tabular" : "tabular"}>{children}</dd>
    </div>
  );
}

const additionner = (montants: Montant[]): Montant =>
  montants.includes(null)
    ? null
    : montants.reduce<number>((somme, montant) => somme + (montant ?? 0), 0);

function SommesPrevues({ apercu }: { apercu: ApercuVersement }) {
  const convertis = apercu.totals.filter(
    ({ contract_currency, currency }) => contract_currency !== currency,
  );
  const devise = apercu.totals[0]?.currency;
  if (!devise || !apercu.exchange_rate) return null;
  const ecart = additionner(convertis.map((total) => total.rounding_minor));
  return (
    <>
      <dl className="flex flex-col gap-1.5 rounded-md bg-structure px-4 py-3 text-small">
        <Repere libelle="À remettre" fort>
          {texteMontant(
            additionner(apercu.totals.map((total) => total.amount_minor)),
            devise,
          )}
        </Repere>
        {convertis.map((total) => (
          <Repere
            key={total.contract_currency}
            libelle={`Salaires fixés en ${total.contract_currency}`}
          >
            {texteMontant(total.net_minor, total.contract_currency)}
          </Repere>
        ))}
        <Repere libelle="Taux">{phraseTauxDate(apercu.exchange_rate)}</Repere>
        {ecart ? (
          <Repere libelle="Arrondi aux billets">
            {texteMontant(ecart, devise)} de plus
          </Repere>
        ) : null}
      </dl>
      {apercu.rounding_unit_minor ? (
        <p className="text-small text-texte-2">
          Un salaire converti monte au billet de{" "}
          {texteMontant(apercu.rounding_unit_minor, devise)} suivant : personne
          ne reçoit moins que son dû. Le taux est gardé avec le versement.
        </p>
      ) : null}
    </>
  );
}

/**
 * Devise remise. Rien à choisir tant que chacun reçoit celle de son contrat ; sinon,
 * l'écran montre la somme, le taux et l'arrondi avant d'enregistrer.
 */
export function ChampDevise({
  contrats,
  chemin,
}: {
  /** Devises des contrats payés par ce versement. */
  contrats: readonly Currency[];
  /** Aperçu calculé par l'API pour ce cycle ou cette fiche. */
  chemin: string;
}) {
  const { setValue, clearErrors } = useFormContext();
  const [devise, jour] = useWatch({ name: ["currency", "payment_date"] }) as [
    string,
    string,
  ];
  const change = devise !== "" && contrats.some((contrat) => contrat !== devise);
  const apercu = useLecture<ApercuVersement>(change ? chemin : null, {
    parametres: { currency: devise, payment_date: jour },
  });
  // Le serveur refuse un taux que cet écran n'a pas montré. Sans taux validé, il dit
  // lui-même pourquoi, sous la devise.
  const taux = !change
    ? ""
    : (apercu.data?.exchange_rate?.id ?? (apercu.error ? "" : ATTENTE));
  React.useEffect(() => {
    setValue("exchange_rate_id", taux);
    clearErrors("exchange_rate_id");
  }, [setValue, clearErrors, taux]);
  const seule = contrats.length === 1 ? contrats[0]! : null;
  const celleDuContrat = seule
    ? `${NOMS[seule]}, comme au contrat`
    : "Celle de chaque contrat";
  return (
    <>
      <ChampChoix
        nom="currency"
        libelle="Devise remise"
        facultatif
        invite={celleDuContrat}
        optionVide={celleDuContrat}
        options={(["USD", "CDF"] as const)
          .filter((code) => code !== seule)
          .map((code) => ({
            valeur: code,
            libelle: seule ? NOMS[code] : `${NOMS[code]}, pour tous`,
          }))}
      />
      {!change ? null : apercu.error?.code === "EXCHANGE_RATE_REQUIRED" ? (
        <Alerte
          ton="attention"
          titre="Aucun taux de change validé ce jour-là"
          action={
            <Button asChild variant="secondary">
              <Link href="/finances/taux">Ouvrir les taux de change</Link>
            </Button>
          }
        >
          Faites valider un taux, ou choisissez une date où il était en vigueur.
        </Alerte>
      ) : (
        <EtatLecture
          lecture={apercu}
          titreErreur="La somme à remettre n'a pas pu être calculée."
        >
          {(donnees) => <SommesPrevues apercu={donnees} />}
        </EtatLecture>
      )}
    </>
  );
}

const salaries = (nombre: number) =>
  `${nombre} employé${nombre > 1 ? "s" : ""}`;

/** Ce qui est sorti de la caisse ou de la banque, dès qu'une devise a changé. */
export function SectionSommesRemises({
  sommes,
}: {
  sommes: readonly SommeRemise[];
}) {
  if (sommes.every(({ exchange_rate }) => exchange_rate === null)) return null;
  return (
    <SectionPage titre="Sommes remises">
      <ul className="flex flex-col">
        {sommes.map((somme) => (
          <li
            key={`${somme.contract_currency}-${somme.currency}-${somme.exchange_rate?.id ?? ""}`}
            className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-1 border-b border-separateur py-3 text-small last:border-b-0"
          >
            <div className="flex min-w-0 flex-col gap-0.5">
              <span className="font-medium">
                {salaries(somme.employee_count)}, contrat en{" "}
                {somme.contract_currency}
              </span>
              <span className="text-texte-2">
                {somme.exchange_rate
                  ? `Pour ${texteMontant(somme.net_minor, somme.contract_currency)}, à ${phraseTauxDate(somme.exchange_rate)}`
                  : "Dans la devise du contrat"}
                {somme.rounding_minor
                  ? `. Arrondi aux billets : ${texteMontant(somme.rounding_minor, somme.currency)} de plus`
                  : null}
              </span>
            </div>
            <span className="font-semibold">
              <MontantPaie
                valeur={somme.amount_minor}
                devise={somme.currency}
              />
            </span>
          </li>
        ))}
      </ul>
    </SectionPage>
  );
}

/** « 1 140 050 CDF pour 400,01 USD, à 1 USD = 2 850 CDF… » d'un seul salaire. */
export function phraseRemise(
  remise: {
    currency: Currency;
    amount_minor: Montant;
    rounding_minor: Montant;
    exchange_rate: TauxDeChange | null;
  },
  net: { montant: Montant; devise: Currency },
): string | null {
  if (!remise.exchange_rate) return null;
  const arrondi = remise.rounding_minor
    ? ` Arrondi au billet supérieur : ${texteMontant(remise.rounding_minor, remise.currency)} de plus.`
    : "";
  return `Somme remise : ${texteMontant(remise.amount_minor, remise.currency)}, pour ${texteMontant(net.montant, net.devise)}, à ${phraseTauxDate(remise.exchange_rate)}.${arrondi}`;
}
