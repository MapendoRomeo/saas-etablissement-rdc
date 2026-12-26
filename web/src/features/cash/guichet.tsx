"use client";

/**
 * Guichet (US-13-04) : élève, factures dues, montant, confirmation, reçu. Tout
 * se fait au clavier ; l'affectation proposée part de l'échéance la plus
 * ancienne et reste modifiable.
 */

import * as React from "react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { useWatch } from "react-hook-form";
import { ArrowRight, RotateCcw } from "lucide-react";
import { z } from "zod";
import {
  ChampChoix,
  ChampDate,
  ChampSegmente,
  ChampTexte,
  Champ,
  Formulaire,
  choixRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { ApercuDocument } from "@/components/patterns/apercu-document";
import { Avancement } from "@/components/patterns/avancement";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { FormField } from "@/components/patterns/form-field";
import { Initiales } from "@/components/patterns/initiales";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { SelecteurRecherche } from "@/components/patterns/selecteur-recherche";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { useEcriture, useInvalider, useLecture } from "@/lib/api/requetes";
import {
  enSaisie,
  enUniteMineure,
  formatDate,
  formatMontant,
  type Currency,
} from "@/lib/format";
import { cn } from "@/lib/utils";
import { DEVISES, PAYEURS, phraseTaux } from "@/features/cash/affichage";
import { CocheTracee } from "@/features/cash/coche";
import { UtiliserCredit } from "@/features/cash/credit";
import {
  montantPourSolder,
  proposerAffectations,
  repartir,
  type PartDemandee,
  type RefusRepartition,
} from "@/features/cash/repartition";
import type {
  ClasseRef,
  EleveRef,
  FactureDue,
  Guichet,
  PaiementDetaille,
  SituationEleve,
  TauxApplique,
} from "@/features/cash/types";
import {
  Coupon,
  ENCRE_DEVISE,
  MontantGeant,
  NOM_DEVISE,
  aplatDevise,
} from "@/features/finance/montants";

type EleveTrouve = EleveRef & { class?: ClasseRef | null };

type CorpsPaiement = {
  student_id: string;
  amount_minor: number;
  currency: Currency;
  payment_method_id: string;
  cash_register_id: string | null;
  reference: string | null;
  payer_type: string;
  payer_person_id: string | null;
  payer_name: string;
  /** Jour où l'argent est arrivé, s'il précède aujourd'hui. */
  received_on: string | null;
  exchange_rate_id: string | null;
  allocations: { invoice_id: string; amount_invoice_minor: number }[];
  expected_credit_minor: number;
};

/** Refus dus à un changement depuis l'affichage : il faut relire le guichet. */
const A_ACTUALISER = new Set([
  "ALLOCATION_EXCEEDS_BALANCE",
  "INVOICE_NOT_PAYABLE",
  "EXCHANGE_RATE_OUTDATED",
  "PAYMENT_PREVIEW_OUTDATED",
  "CASH_SESSION_REQUIRED",
  "PAYER_NOT_LINKED",
]);

/** Comme le serveur : plus ancienne, la date de réception est mal tapée. */
const RECEPTION_MAX_JOURS = 366;
const joursEntre = (debut: string, fin: string) =>
  (Date.parse(fin) - Date.parse(debut)) / 86_400_000;

export function EcranGuichet() {
  const initial = useSearchParams().get("eleve");
  const [eleve, setEleve] = React.useState<EleveTrouve | null>(null);
  const [encaisse, setEncaisse] = React.useState<PaiementDetaille | null>(null);
  // Le lien « Encaisser » d'une facture ouvre directement l'élève.
  const [efface, setEfface] = React.useState(false);
  const eleveId = eleve?.id ?? (efface ? null : initial);
  const champEleve = React.useRef<HTMLInputElement>(null);

  const guichet = useLecture<Guichet>(
    eleveId ? "/finance/payments/counter" : null,
    { parametres: { student_id: eleveId }, fraicheur: 0 },
  );
  const situation = guichet.data?.situation ?? null;
  const choisi = eleve ?? situation?.student ?? null;

  React.useEffect(() => {
    if (!initial) champEleve.current?.focus();
  }, [initial]);

  function recommencer() {
    setEncaisse(null);
    setEleve(null);
    setEfface(true);
    requestAnimationFrame(() => champEleve.current?.focus());
  }

  if (encaisse) {
    return <PaiementEnregistre paiement={encaisse} surNouveau={recommencer} />;
  }
  return (
    <CorpsPage largeur="fiche">
      <EntetePage
        titre="Encaisser un paiement"
        avant={
          choisi ? <Initiales nom={choisi.display_name} taille="lg" /> : undefined
        }
      />
      <FormField
        id="guichet-eleve"
        label="Élève"
        help={
          choisi
            ? [choisi.matricule, (eleve?.class ?? situation?.class)?.display_name]
                .filter(Boolean)
                .join(" · ")
            : undefined
        }
        className="max-w-formulaire"
      >
        {(controle) => (
          <SelecteurRecherche<EleveTrouve>
            {...controle}
            ref={champEleve}
            chemin="/students"
            invite="Nom ou matricule"
            aucun="Aucun élève ne correspond."
            valeur={choisi}
            surChangement={(suivant) => {
              setEleve(suivant);
              setEfface(true);
            }}
            cleDe={(e) => e.id}
            libelleDe={(e) => e.display_name}
            detailDe={(e) =>
              [e.matricule, e.class?.display_name].filter(Boolean).join(" · ")
            }
          />
        )}
      </FormField>
      {eleveId ? (
        <EtatLecture
          lecture={guichet}
          titreErreur="La situation de l'élève n'a pas pu être chargée."
        >
          {(donnees) =>
            donnees.situation ? (
              <Encaissement
                key={donnees.situation.student.id}
                guichet={donnees}
                situation={donnees.situation}
                surEncaisse={setEncaisse}
              />
            ) : null
          }
        </EtatLecture>
      ) : (
        // Le guichet attend : hachuré, comme tout ce qui reste à faire.
        <div className="relative flex min-h-80 items-end overflow-hidden rounded-xl bg-structure p-6 md:p-8">
          <span
            aria-hidden="true"
            className="hachure absolute inset-0 text-texte-3 opacity-20"
          />
          <p className="relative rounded-full bg-fond px-4 py-2 text-small text-texte-2">
            Cherchez l&apos;élève pour afficher ses factures dues.
          </p>
        </div>
      )}
    </CorpsPage>
  );
}

/**
 * Qui paie : une personne du dossier de l'élève (`type:identifiant`), sinon un
 * employé ou une autre personne, dont on écrit le nom.
 */
function payeursProposes({ known_payers = [] }: SituationEleve) {
  return [
    ...known_payers.map(({ type, person_id, name }) => ({
      valeur: `${type}:${person_id}`,
      libelle: `${name} (${PAYEURS[type]})`,
    })),
    { valeur: "employee", libelle: "Un employé de l'école" },
    { valeur: "other", libelle: "Une autre personne" },
  ];
}

const nomLibre = (payeur: string | undefined) =>
  payeur === "employee" || payeur === "other";

function construireSchema(guichet: Guichet) {
  return z
    .object({
      amount_minor: z.string(),
      currency: z.enum(["USD", "CDF"]),
      payment_method_id: choixRequis("Choisissez un mode de paiement."),
      cash_register_id: z.string(),
      reference: z.string().trim().max(100, "100 caractères au maximum."),
      received_on: z.string(),
      payeur: choixRequis("Indiquez qui paie."),
      payer_name: z.string().trim().max(150, "150 caractères au maximum."),
    })
    .superRefine((saisie, contexte) => {
      const refuser = (path: string, message: string) =>
        contexte.addIssue({ code: "custom", path: [path], message });
      const montant = enUniteMineure(saisie.amount_minor, saisie.currency);
      if (montant === null || montant <= 0) {
        refuser(
          "amount_minor",
          saisie.currency === "CDF"
            ? "Indiquez un montant en francs, sans centimes."
            : "Indiquez un montant valide.",
        );
      }
      const mode = guichet.methods.find((m) => m.id === saisie.payment_method_id);
      if (mode?.requires_reference && saisie.reference === "") {
        refuser("reference", "Indiquez la référence de l'opération.");
      }
      if (mode?.kind === "cash" && saisie.cash_register_id === "") {
        refuser("cash_register_id", "Choisissez une caisse ouverte.");
      }
      if (mode?.kind !== "cash" && saisie.received_on === "") {
        refuser("received_on", "Indiquez quand l'argent est arrivé.");
      }
      if (mode?.kind !== "cash" && saisie.received_on > guichet.today) {
        refuser("received_on", "Cette date est à venir.");
      }
      if (
        mode?.kind !== "cash" &&
        joursEntre(saisie.received_on, guichet.today) > RECEPTION_MAX_JOURS
      ) {
        refuser("received_on", "Cette date a plus d'un an : vérifiez l'année.");
      }
      if (nomLibre(saisie.payeur) && saisie.payer_name === "") {
        refuser("payer_name", "Indiquez le nom de la personne qui paie.");
      }
    });
}

/** Caisses ouvertes dans la devise, celle de l'utilisateur en premier. */
function caissesOuvertes(guichet: Guichet, devise: Currency) {
  return guichet.registers
    .filter((caisse) => caisse.currency === devise && caisse.session)
    .sort((a, b) => Number(b.session!.mine) - Number(a.session!.mine));
}

/**
 * Devise proposée : celle de la première facture due, sauf si seule une caisse
 * dans l'autre devise est ouverte. Le guichet encaisse d'abord ce qu'il peut.
 */
function deviseProposee(guichet: Guichet, factures: readonly FactureDue[]): Currency {
  const due = factures[0]?.currency ?? guichet.base_currency;
  const autre = due === "USD" ? "CDF" : "USD";
  const ouverte = (devise: Currency) => caissesOuvertes(guichet, devise).length > 0;
  return !ouverte(due) && ouverte(autre) && guichet.exchange_rate ? autre : due;
}

function messageRefus(refus: RefusRepartition, autreJour: boolean): string {
  switch (refus.motif) {
    case "taux":
      return autreJour
        ? "Aucun taux de change validé n'était en vigueur ce jour-là : ce montant ne peut pas être converti."
        : "Aucun taux de change validé n'est en vigueur : ce montant ne peut pas être converti.";
    case "depassement":
      return `Les montants affectés dépassent le paiement. Ce paiement permet d'affecter ${formatMontant(refus.disponible, refus.devise)}.`;
    case "part":
      return "Un montant affecté est trop faible pour être converti.";
  }
}

function Encaissement({
  guichet,
  situation,
  surEncaisse,
}: {
  guichet: Guichet;
  situation: SituationEleve;
  surEncaisse: (paiement: PaiementDetaille) => void;
}) {
  const { invoices: factures, credits } = situation;
  const deviseInitiale = deviseProposee(guichet, factures);
  const payeurs = payeursProposes(situation);
  const formulaire = useFormulaire({
    schema: construireSchema(guichet),
    valeurs: {
      amount_minor: "",
      currency: deviseInitiale,
      payment_method_id: guichet.methods[0]?.id ?? "",
      cash_register_id: caissesOuvertes(guichet, deviseInitiale)[0]?.id ?? "",
      reference: "",
      received_on: guichet.today,
      payeur:
        payeurs.find(({ valeur }) => valeur.startsWith("guardian:"))?.valeur ??
        "other",
      payer_name: situation.known_payers ? "" : (situation.payers[0] ?? ""),
    },
  });
  const { control, setValue, setFocus } = formulaire;
  const saisie = useWatch({ control });
  const devise = saisie.currency ?? deviseInitiale;
  const mode = guichet.methods.find((m) => m.id === saisie.payment_method_id);
  const caisses = caissesOuvertes(guichet, devise);
  const montant = enUniteMineure(saisie.amount_minor ?? "", devise) ?? 0;

  // Des espèces se comptent le jour même. Un virement a pu arriver avant : il se
  // convertit alors au taux de ce jour-là.
  const recuLe = saisie.received_on ?? "";
  const autreJour =
    mode?.kind !== "cash" && recuLe !== "" && recuLe < guichet.today
      ? recuLe
      : null;
  const tauxPasse = useLecture<Guichet>(
    autreJour ? "/finance/payments/counter" : null,
    {
      parametres: { student_id: situation.student.id, received_on: autreJour },
      fraicheur: 0,
    },
  );
  const taux = autreJour
    ? (tauxPasse.data?.exchange_rate ?? null)
    : guichet.exchange_rate;
  const tauxInconnu = autreJour !== null && !tauxPasse.data;

  /** Montants saisis à la main ; `null` tant que la proposition s'applique. */
  const [manuel, setManuel] = React.useState<Record<string, string> | null>(null);
  const proposition = React.useMemo(
    () => proposerAffectations(factures, montant, devise, taux),
    [factures, montant, devise, taux],
  );
  const texteAffecte = (facture: FactureDue) => {
    if (manuel) return manuel[facture.id] ?? "";
    const part = proposition.get(facture.id);
    return part ? enSaisie(part, facture.currency) : "";
  };
  const lignes = factures.map((facture) => {
    const texte = texteAffecte(facture).trim();
    const part = texte === "" ? 0 : enUniteMineure(texte, facture.currency);
    const erreur =
      part === null
        ? "Montant invalide."
        : part > facture.balance_minor
          ? "Supérieur au solde."
          : null;
    return { facture, texte, part: part ?? 0, erreur };
  });
  const parts: PartDemandee[] = lignes
    .filter((ligne) => ligne.part > 0)
    .map(({ facture, part }) => ({
      facture: facture.id,
      devise: facture.currency,
      montant: part,
    }));
  const calcul = repartir({
    montant,
    devise,
    reference: guichet.base_currency,
    taux,
    parts,
  });
  const saisieInvalide = lignes.some((ligne) => ligne.erreur !== null);
  const conversion =
    devise !== guichet.base_currency || parts.some((p) => p.devise !== devise);

  const [aConfirmer, setAConfirmer] = React.useState<CorpsPaiement | null>(null);
  const invalider = useInvalider();
  const encaisser = useEcriture<CorpsPaiement, PaiementDetaille>({
    chemin: "/finance/payments",
    idempotente: true,
    invalide: ["/finance"],
    apresSucces: surEncaisse,
  });

  React.useEffect(() => {
    setFocus("amount_minor");
  }, [setFocus]);

  // Une caisse tient une seule devise : elle suit le choix de la devise.
  const caisseRetenue = caisses.some((c) => c.id === saisie.cash_register_id)
    ? saisie.cash_register_id
    : (caisses[0]?.id ?? "");
  React.useEffect(() => {
    if (caisseRetenue !== saisie.cash_register_id) {
      setValue("cash_register_id", caisseRetenue ?? "");
    }
  }, [caisseRetenue, saisie.cash_register_id, setValue]);

  if (guichet.methods.length === 0) {
    return (
      <EmptyState
        title="Aucun mode de paiement n'est configuré."
        description="Ajoutez au moins un mode de paiement pour pouvoir encaisser."
        action={
          <Button asChild variant="secondary">
            <Link href="/configuration/finances?onglet=encaissement">
              Configurer l&apos;encaissement
            </Link>
          </Button>
        }
      />
    );
  }

  const solder = montantPourSolder(factures, devise, taux);
  const especesSansCaisse = mode?.kind === "cash" && caisses.length === 0;

  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={(valeurs) => {
        if (!calcul.ok || saisieInvalide || tauxInconnu) return;
        encaisser.reset();
        const [type = "other", personne = null] = valeurs.payeur.split(":");
        const connu = situation.known_payers?.find(
          ({ person_id }) => person_id === personne,
        );
        setAConfirmer({
          student_id: situation.student.id,
          amount_minor: montant,
          currency: valeurs.currency,
          payment_method_id: valeurs.payment_method_id,
          cash_register_id:
            mode?.kind === "cash" ? valeurs.cash_register_id : null,
          reference: valeurs.reference || null,
          payer_type: type,
          payer_person_id: personne,
          payer_name: connu?.name ?? valeurs.payer_name,
          received_on: autreJour,
          exchange_rate_id: conversion ? (taux?.id ?? null) : null,
          allocations: parts.map((part) => ({
            invoice_id: part.facture,
            amount_invoice_minor: part.montant,
          })),
          expected_credit_minor: calcul.repartition.credit,
        });
      }}
      className="grid items-start gap-x-6 gap-y-8 xl:grid-cols-[minmax(0,1fr)_340px]"
    >
      <div className="flex min-w-0 flex-col gap-8">
        <div className="flex flex-col gap-6">
          <div
            className={cn(
              "relative flex flex-col gap-5 rounded-xl p-6 transition-colors duration-300 md:p-8",
              aplatDevise(devise),
            )}
          >
            <SaisieMontant devise={devise} />
            <ChampSegmente
              nom="currency"
              libelle="Devise"
              segments={DEVISES}
              className="md:absolute md:top-6 md:right-6 [&>span:first-child]:sr-only"
            />
            {solder !== null && solder > 0 ? (
              <Button
                variant="secondary"
                className="self-start bg-fond hover:bg-fond active:bg-fond"
                onClick={() => {
                  setManuel(null);
                  setValue("amount_minor", enSaisie(solder, devise), {
                    shouldValidate: true,
                  });
                }}
              >
                Tout régler : {formatMontant(solder, devise)}
              </Button>
            ) : null}
          </div>
          <div className="grid gap-4 md:grid-cols-2">
            <ChampChoix
              nom="payment_method_id"
              libelle="Mode de paiement"
              options={guichet.methods.map((m) => ({ valeur: m.id, libelle: m.name }))}
            />
            {mode?.kind === "cash" ? (
              especesSansCaisse ? null : (
                <ChampChoix
                  nom="cash_register_id"
                  libelle="Caisse"
                  options={caisses.map((c) => ({ valeur: c.id, libelle: c.name }))}
                />
              )
            ) : (
              <>
                <ChampTexte
                  nom="reference"
                  libelle={
                    mode?.kind === "cheque"
                      ? "Numéro du chèque"
                      : "Référence de l'opération"
                  }
                  facultatif={!mode?.requires_reference}
                  maxLength={100}
                />
                <ChampDate
                  nom="received_on"
                  libelle="Argent reçu le"
                  aide="Le jour où l'argent est arrivé, s'il précède aujourd'hui."
                  max={guichet.today}
                />
              </>
            )}
            <ChampChoix nom="payeur" libelle="Payé par" options={payeurs} />
            {nomLibre(saisie.payeur) ? (
              <ChampTexte
                nom="payer_name"
                libelle="Nom de la personne qui paie"
                autoComplete="off"
                maxLength={150}
              />
            ) : null}
          </div>
          {autreJour && tauxPasse.error ? (
            <AlerteErreur
              titre={`Le taux du ${formatDate(autreJour)} n'a pas pu être lu.`}
              requestId={tauxPasse.error.requestId}
              action={
                <Button
                  variant="secondary"
                  onClick={() => void tauxPasse.refetch()}
                >
                  Réessayer
                </Button>
              }
            />
          ) : null}
          {especesSansCaisse ? (
            <Alerte
              ton="attention"
              titre={`Aucune caisse en ${devise} n'est ouverte.`}
              action={
                <Button asChild variant="secondary">
                  <Link href="/finances/caisse">Ouvrir une caisse</Link>
                </Button>
              }
            >
              Des espèces s&apos;encaissent dans une caisse ouverte, tenue dans la
              même devise.
            </Alerte>
          ) : null}
        </div>

        {credits.map((credit) => (
          <UtiliserCredit
            key={credit.id}
            credit={credit}
            factures={factures}
            taux={taux}
          />
        ))}

        <SectionPage
          titre="Factures dues"
          aide={
            factures.length > 0
              ? "Le montant règle d'abord l'échéance la plus ancienne. Vous pouvez modifier l'affectation."
              : undefined
          }
          actions={
            manuel ? (
              <Button variant="ghost" onClick={() => setManuel(null)}>
                <RotateCcw aria-hidden="true" className="size-4.5" />
                Rétablir la proposition
              </Button>
            ) : null
          }
        >
          {factures.length === 0 ? (
            <p className="text-small text-texte-2">
              Cet élève n&apos;a aucune facture due. Le paiement restera en crédit
              sur son compte.
            </p>
          ) : (
            <ul className="flex flex-col" aria-label="Factures dues">
              {lignes.map(({ facture, texte, erreur, part }) => (
                <LigneFactureDue
                  key={facture.id}
                  facture={facture}
                  part={part}
                  texte={texte}
                  erreur={erreur}
                  jour={guichet.today}
                  surSaisie={(suivant) =>
                    setManuel({
                      ...Object.fromEntries(
                        factures.map((f) => [f.id, texteAffecte(f)]),
                      ),
                      [facture.id]: suivant,
                    })
                  }
                />
              ))}
            </ul>
          )}
        </SectionPage>
      </div>

      <aside
        aria-label="Récapitulatif"
        className="flex min-w-0 flex-col gap-6 rounded-xl bg-structure p-6 xl:sticky xl:top-20"
      >
        <Recapitulatif
          montant={montant}
          devise={devise}
          reference={guichet.base_currency}
          taux={taux}
          factures={factures}
          parts={parts}
          credit={calcul.ok ? calcul.repartition.credit : null}
          equivalent={calcul.ok ? calcul.repartition.equivalent : null}
        />
        {montant > 0 && !calcul.ok && !tauxInconnu ? (
          <p role="alert" className="text-small text-danger">
            {messageRefus(calcul.refus, autreJour !== null)}
          </p>
        ) : null}
        <Button
          type="submit"
          size="lg"
          className="h-14 text-headline"
          disabled={tauxInconnu}
        >
          {montant > 0
            ? `Encaisser ${formatMontant(montant, devise)}`
            : "Encaisser"}
        </Button>
      </aside>

      <ConfirmDialog
        open={aConfirmer !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) setAConfirmer(null);
        }}
        title={`Encaisser ${formatMontant(aConfirmer?.amount_minor ?? 0, aConfirmer?.currency ?? devise)} ?`}
        description={
          <>
            <p>
              {situation.student.display_name}, payé par{" "}
              {aConfirmer?.payer_name ?? ""} ({mode?.name}).
              {aConfirmer?.received_on
                ? ` Argent reçu le ${formatDate(aConfirmer.received_on)}.`
                : ""}
            </p>
            {calcul.ok && calcul.repartition.equivalent !== null && taux ? (
              <p>
                Soit{" "}
                {formatMontant(
                  calcul.repartition.equivalent,
                  guichet.base_currency,
                )}{" "}
                au taux de {phraseTaux(taux)}.
              </p>
            ) : null}
            <p>
              {parts.length === 0
                ? "Aucune facture n'est réglée."
                : `${parts.length} facture${parts.length > 1 ? "s" : ""} réglée${parts.length > 1 ? "s" : ""} en tout ou partie.`}
              {aConfirmer && aConfirmer.expected_credit_minor > 0
                ? ` ${formatMontant(aConfirmer.expected_credit_minor, aConfirmer.currency)} resteront en crédit sur le compte de l'élève.`
                : ""}
            </p>
            <p>Un paiement enregistré ne se modifie plus.</p>
          </>
        }
        confirmLabel="Enregistrer le paiement"
        loadingLabel="Enregistrement…"
        loading={encaisser.isPending}
        error={encaisser.error?.message}
        onConfirm={() => {
          if (!aConfirmer) return;
          encaisser.mutate(aConfirmer, {
            onError: (erreur) => {
              if (A_ACTUALISER.has(erreur.code)) {
                void invalider("/finance/payments/counter");
              }
            },
          });
        }}
      />
      {encaisser.error && !aConfirmer ? (
        <AlerteErreur
          titre={encaisser.error.message}
          requestId={encaisser.error.requestId}
          className="xl:col-span-2"
        />
      ) : null}
    </Formulaire>
  );
}

/**
 * Le montant se tape comme sur un terminal de paiement. La copie invisible de la
 * saisie donne sa largeur au champ : la devise suit le dernier chiffre.
 */
function SaisieMontant({ devise }: { devise: Currency }) {
  return (
    <Champ
      nom="amount_minor"
      libelle="Montant reçu"
      className="@container [&>label]:text-inherit"
    >
      {(controle) => (
        <div
          onClick={(evenement) =>
            evenement.currentTarget.querySelector("input")?.focus()
          }
          className="flex cursor-text items-baseline gap-3 border-b-2 border-current/25 pt-3 pb-2 text-encaisse leading-none font-semibold tracking-tighter tabular transition-colors focus-within:border-current"
        >
          <span className="inline-grid min-w-0 max-w-full overflow-hidden">
            <span
              aria-hidden="true"
              className="invisible col-start-1 row-start-1 pr-1 whitespace-pre"
            >
              {controle.value || "0"}
            </span>
            <input
              {...controle}
              type="text"
              size={1}
              inputMode="decimal"
              autoComplete="off"
              placeholder="0"
              // Largeur donnée par le texte au-dessus, pas par le champ : la devise
              // reste contre le chiffre.
              className="col-start-1 row-start-1 w-0 min-w-full bg-transparent tracking-tighter outline-none placeholder:text-current placeholder:opacity-35"
            />
          </span>
          <span className="text-unite-saisie font-medium tracking-normal">
            {devise}
          </span>
        </div>
      )}
    </Champ>
  );
}

function LigneFactureDue({
  facture,
  part,
  texte,
  erreur,
  jour,
  surSaisie,
}: {
  facture: FactureDue;
  /** Ce que ce paiement réglerait : la barre avance pendant la saisie. */
  part: number;
  texte: string;
  erreur: string | null;
  jour: string;
  surSaisie: (texte: string) => void;
}) {
  const id = React.useId();
  const retard = facture.overdue_minor > 0;
  const du = facture.total_minor - (facture.credited_minor ?? 0);
  const regle = Math.min(du, facture.paid_minor + part);
  return (
    <li className="grid gap-x-6 gap-y-3 border-b border-separateur py-4 last:border-b-0 md:grid-cols-[minmax(0,1fr)_11.5rem] md:items-center">
      <div className="flex min-w-0 flex-col gap-2">
        <div className="flex flex-wrap items-baseline justify-between gap-x-4">
          <span className="text-small font-semibold">
            {facture.number}
            {facture.label ? (
              <span className="font-normal text-texte-2"> · {facture.label}</span>
            ) : null}
          </span>
          <span className="text-small font-semibold tabular">
            <span className="font-normal text-texte-2">Solde </span>
            {formatMontant(facture.balance_minor, facture.currency)}
          </span>
        </div>
        <Avancement
          fait={regle}
          total={du}
          libelle={`${formatMontant(regle, facture.currency)} réglés sur ${formatMontant(du, facture.currency)}`}
          className={cn("h-2.5", ENCRE_DEVISE[facture.currency])}
        />
        <span className={cn("text-caption", retard ? "text-alerte" : "text-texte-2")}>
          {retard
            ? `En retard depuis le ${formatDate(facture.next_due_date)}`
            : facture.next_due_date === jour
              ? "À payer aujourd'hui"
              : `À payer avant le ${formatDate(facture.next_due_date)}`}
        </span>
      </div>
      <div className="flex flex-col gap-1">
        <div className="relative">
          <Input
            id={id}
            aria-label={`Montant affecté à ${facture.number}`}
            aria-invalid={erreur ? true : undefined}
            aria-describedby={erreur ? `${id}-erreur` : undefined}
            inputMode="decimal"
            autoComplete="off"
            placeholder="0"
            value={texte}
            onChange={(evenement) => surSaisie(evenement.target.value)}
            className="pr-14 text-right tabular"
          />
          <span className="pointer-events-none absolute inset-y-0 right-3 flex items-center text-small text-texte-2">
            {facture.currency}
          </span>
        </div>
        {erreur ? (
          <p id={`${id}-erreur`} role="alert" className="text-caption text-danger">
            {erreur}
          </p>
        ) : null}
      </div>
    </li>
  );
}

function Recapitulatif({
  montant,
  devise,
  reference,
  taux,
  factures,
  parts,
  credit,
  equivalent,
}: {
  montant: number;
  devise: Currency;
  reference: Currency;
  taux: TauxApplique | null;
  factures: readonly FactureDue[];
  parts: readonly PartDemandee[];
  credit: number | null;
  equivalent: number | null;
}) {
  const converti =
    taux && (equivalent !== null || parts.some((p) => p.devise !== devise));
  const regle = (d: Currency) =>
    parts
      .filter((part) => part.devise === d)
      .reduce((somme, part) => somme + part.montant, 0);
  const affecte = DEVISES.flatMap(({ valeur: d }) =>
    regle(d) > 0 ? [formatMontant(regle(d), d)] : [],
  );
  const dus = DEVISES.flatMap(({ valeur: d }) => {
    const du = factures
      .filter((facture) => facture.currency === d)
      .reduce((somme, facture) => somme + facture.balance_minor, 0);
    return du > 0 ? [{ devise: d, du, regle: Math.min(du, regle(d)) }] : [];
  });
  return (
    <div aria-live="polite" className="flex flex-col gap-5">
      <div className="flex flex-col gap-0.5">
        <span className="text-small text-texte-2">Montant reçu</span>
        <span className="text-title font-semibold tabular">
          {formatMontant(montant, devise)}
        </span>
        {equivalent !== null && montant > 0 ? (
          <span className="text-headline font-semibold tabular">
            soit {formatMontant(equivalent, reference)}
          </span>
        ) : null}
        {converti ? (
          <span className="text-caption text-texte-2">
            {phraseTaux(taux)}, taux du {formatDate(taux.effective_at)}
          </span>
        ) : null}
      </div>
      {dus.map(({ devise: d, du, regle: deja }) => (
        <div key={d} className="flex flex-col gap-1.5">
          <span className="text-small text-texte-2">
            Reste dû{dus.length > 1 ? ` en ${NOM_DEVISE[d]}` : ""}
          </span>
          <MontantGeant mineur={du - deja} devise={d} taille={2.5} className="pb-1" />
          <Avancement
            fait={deja}
            total={du}
            libelle={`Ce paiement règle ${formatMontant(deja, d)} sur ${formatMontant(du, d)} dus`}
            className={ENCRE_DEVISE[d]}
          />
        </div>
      ))}
      <dl className="flex flex-col gap-1 text-small">
        <div className="flex justify-between gap-4">
          <dt className="text-texte-2">Affecté aux factures</dt>
          <dd className="text-right font-medium tabular">
            {affecte.length > 0 ? affecte.join(" + ") : "—"}
          </dd>
        </div>
        {credit !== null && credit > 0 ? (
          <div className="flex justify-between gap-4">
            <dt className="text-texte-2">Crédit de l&apos;élève</dt>
            <dd className="text-right font-semibold text-alerte tabular">
              {formatMontant(credit, devise)}
            </dd>
          </div>
        ) : null}
      </dl>
    </div>
  );
}

function PaiementEnregistre({
  paiement,
  surNouveau,
}: {
  paiement: PaiementDetaille;
  surNouveau: () => void;
}) {
  const conteneur = React.useRef<HTMLDivElement>(null);
  React.useEffect(() => {
    conteneur.current?.focus();
  }, []);
  const { student: eleve, receipt: recu, credit } = paiement;
  return (
    <CorpsPage largeur="fiche">
      <div ref={conteneur} tabIndex={-1} className="flex flex-col gap-7 outline-none">
        <EntetePage
          titre="Paiement enregistré"
          avant={<CocheTracee />}
          contexte={[recu ? `Reçu ${recu.number}` : null, eleve.display_name]}
        />
        <div className="grid items-start gap-8 xl:grid-cols-[minmax(0,5fr)_minmax(0,6fr)]">
          <div className="flex min-w-0 flex-col gap-6">
            <Coupon
              devise={paiement.currency}
              haut={
                <div className="flex flex-col gap-3">
                  <span className="text-small font-semibold">Montant encaissé</span>
                  <MontantGeant
                    mineur={paiement.amount_minor}
                    devise={paiement.currency}
                  />
                </div>
              }
              bas={
                <div className="flex flex-col gap-3">
                  <span className="flex items-center gap-3 text-headline font-semibold">
                    <Initiales nom={eleve.display_name} className="ring-2 ring-fond" />
                    {eleve.display_name}
                  </span>
                  {credit ? (
                    <span className="text-small">
                      Crédit de l&apos;élève :{" "}
                      <span className="font-semibold tabular">
                        {formatMontant(credit.remaining_minor, credit.currency)}
                      </span>
                    </span>
                  ) : null}
                </div>
              }
            />
            <div className="flex flex-wrap gap-2">
              <Button size="lg" onClick={surNouveau}>
                Encaisser un autre paiement
                <ArrowRight aria-hidden="true" className="size-4.5" />
              </Button>
              <Button asChild size="lg" variant="secondary">
                <Link href={`/finances/paiements/${paiement.id}`}>
                  Voir le paiement
                </Link>
              </Button>
            </div>
          </div>
          {recu ? (
            <ApercuDocument
              chemin={`/finance/receipts/${recu.id}/pdf`}
              titre={`Reçu ${recu.number}`}
              nomFichier={`recu-${recu.number}.pdf`}
            />
          ) : null}
        </div>
      </div>
    </CorpsPage>
  );
}
