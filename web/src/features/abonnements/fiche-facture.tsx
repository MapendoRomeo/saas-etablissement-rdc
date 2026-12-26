"use client";

/** Fiche d'une facture : règlement idempotent, avoir, réémission. */

import * as React from "react";
import { FileMinus, FilePlus } from "lucide-react";
import { useRouter } from "next/navigation";
import { useWatch } from "react-hook-form";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampDate,
  ChampMontant,
  ChampSegmente,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  choixRequis,
  dateRequise,
  texteOptionnel,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { StatusBadge } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { BoutonPdf } from "@/features/abonnements/bouton-pdf";
import { DetailFacture } from "@/features/abonnements/detail-facture";
import { EchecEcriture } from "@/features/abonnements/echec-ecriture";
import { CHEMIN_FACTURES } from "@/features/abonnements/factures";
import { motifRequis } from "@/features/abonnements/fiche-abonnement";
import {
  MODES_REGLEMENT,
  apparenceFacture,
  type FactureARegler,
  type FactureComplete,
} from "@/features/abonnements/types";
import {
  ErreurApi,
  useEcriture,
  useInvalider,
  useLecture,
} from "@/lib/api/requetes";
import {
  aujourdhui,
  enSaisie,
  enUniteMineure,
  formatDateHeure,
  formatDecimal,
  formatMontant,
  type Currency,
} from "@/lib/format";
import { usePermissions } from "@/lib/session";

const INVALIDE = [
  CHEMIN_FACTURES,
  "/platform/subscriptions",
  "/platform/tenants",
  "/platform/overview",
  "/platform/reports/result",
];

const schemaReglement = z
  .object({
    currency: z.string(),
    amount: z.string(),
    method: choixRequis("Choisissez le mode de règlement."),
    reference: texteOptionnel(120),
    paid_on: dateRequise("Indiquez la date du règlement."),
  })
  .refine(
    ({ amount, currency }) =>
      (enUniteMineure(amount, currency as Currency) ?? 0) > 0,
    {
      path: ["amount"],
      message: "Indiquez un montant valide ; les francs n'ont pas de centimes.",
    },
  )
  .refine(({ method, reference }) => method === "cash" || reference !== null, {
    path: ["reference"],
    message: "Indiquez la référence de l'opération.",
  });

function FormulaireReglement({
  facture,
  surFin,
}: {
  facture: FactureARegler;
  surFin: () => void;
}) {
  const { settlement } = facture;
  const formulaire = useFormulaire({
    schema: schemaReglement,
    valeurs: {
      currency: facture.currency,
      amount: enSaisie(facture.balance_minor, facture.currency),
      method: "",
      reference: "",
      paid_on: aujourdhui(),
    },
  });
  const { control, setValue } = formulaire;
  const devise = useWatch({ control, name: "currency" }) as Currency;
  const convertit = devise !== facture.currency;
  // Le solde proposé suit la devise ; le serveur l'a déjà converti.
  const solde = convertit ? settlement?.balance_minor : facture.balance_minor;
  React.useEffect(() => {
    setValue("amount", solde === undefined ? "" : enSaisie(solde, devise));
  }, [setValue, solde, devise]);
  const invalider = useInvalider();
  const encaisser = useEcriture<
    z.output<typeof schemaReglement>,
    { invoice: FactureComplete }
  >({
    chemin: `${CHEMIN_FACTURES}/${facture.id}/payments`,
    corps: ({ amount, ...saisie }) => ({
      ...saisie,
      amount_minor: enUniteMineure(amount, saisie.currency as Currency),
      exchange_rate_id: convertit ? settlement?.exchange_rate.id : null,
    }),
    idempotente: true,
    invalide: INVALIDE,
    succes: ({ invoice }) =>
      invoice.status === "paid"
        ? "Règlement enregistré, facture soldée."
        : "Règlement enregistré.",
    apresSucces: surFin,
  });
  const taux = settlement?.exchange_rate;
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={async (saisie) => {
        try {
          await encaisser.mutateAsync(saisie);
        } catch (erreur) {
          // Taux remplacé entre-temps : la fiche relue propose le nouveau solde.
          if (erreur instanceof ErreurApi && erreur.code === "RATE_OUTDATED") {
            await invalider(`${CHEMIN_FACTURES}/${facture.id}`);
          }
          throw erreur;
        }
      }}
      correspondances={{ amount_minor: "amount" }}
    >
      <ChampSegmente
        nom="currency"
        libelle="Devise reçue"
        segments={[
          { valeur: "USD", libelle: "USD" },
          { valeur: "CDF", libelle: "CDF" },
        ]}
      />
      {convertit && !taux ? (
        <Alerte
          ton="attention"
          titre="Aucun taux de change n'est en vigueur."
        >
          Saisissez-le d&apos;abord depuis Facturation, Taux de change.
        </Alerte>
      ) : (
        <ChampMontant
          nom="amount"
          libelle="Montant reçu"
          devise={devise}
          aide={
            convertit && taux
              ? `Reste dû : ${formatMontant(solde ?? 0, devise)} au taux de 1 USD = ${formatDecimal(taux.rate)} CDF (${taux.source}, ${formatDateHeure(taux.effective_at)}).`
              : `Reste dû : ${formatMontant(facture.balance_minor, facture.currency)}.`
          }
        />
      )}
      <ChampChoix
        nom="method"
        libelle="Mode de règlement"
        options={Object.entries(MODES_REGLEMENT).map(([valeur, libelle]) => ({
          valeur,
          libelle,
        }))}
      />
      <ChampTexte
        nom="reference"
        libelle="Référence"
        aide="Numéro du virement ou de la transaction ; inutile pour des espèces."
        facultatif
      />
      <ChampDate nom="paid_on" libelle="Date du règlement" max={aujourdhui()} />
      <ActionsFormulaire
        libelle="Enregistrer le règlement"
        surAnnulation={surFin}
        desactive={convertit && !taux}
      />
    </Formulaire>
  );
}


function FormulaireAvoir({
  facture,
  surFin,
}: {
  facture: FactureComplete;
  surFin: () => void;
}) {
  const disponible = facture.amount_minor - facture.credited_minor;
  const schema = z.object({
    amount: z.string().refine((saisie) => {
      const mineur = enUniteMineure(saisie, facture.currency);
      return mineur !== null && mineur > 0 && mineur <= disponible;
    }, `Indiquez un montant de ${formatMontant(disponible, facture.currency)} au plus.`),
    reason: motifRequis,
  });
  const formulaire = useFormulaire({
    schema,
    valeurs: { amount: enSaisie(disponible, facture.currency), reason: "" },
  });
  const emettre = useEcriture<
    { amount: string; reason: string },
    { invoice: FactureComplete }
  >({
    chemin: `${CHEMIN_FACTURES}/${facture.id}/credit-notes`,
    corps: ({ amount, reason }) => ({
      amount_minor: enUniteMineure(amount, facture.currency),
      reason,
    }),
    idempotente: true,
    invalide: INVALIDE,
    succes: "Avoir émis.",
    apresSucces: surFin,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={emettre.mutateAsync}
      correspondances={{ amount_minor: "amount" }}
    >
      <p className="text-small text-texte-2">
        Une facture émise ne se modifie pas. L&apos;avoir la corrige et garde la
        trace de l&apos;erreur ; pour le montant total, il l&apos;annule.
      </p>
      <ChampMontant
        nom="amount"
        libelle="Montant de l'avoir"
        devise={facture.currency}
      />
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        lignes={3}
        aide="Visible par l'établissement."
      />
      <ActionsFormulaire libelle="Émettre l'avoir" surAnnulation={surFin} />
    </Formulaire>
  );
}

function Contenu({ facture }: { facture: FactureARegler }) {
  const { peut } = usePermissions();
  const router = useRouter();
  const [panneau, setPanneau] = React.useState<"reglement" | "avoir" | null>(
    null,
  );
  const reemettre = useEcriture<void, FactureComplete>({
    chemin: CHEMIN_FACTURES,
    corps: () => ({ subscription_id: facture.subscription_id }),
    invalide: INVALIDE,
    succes: (nouvelle) => `Facture ${nouvelle.number} émise.`,
    apresSucces: (nouvelle) =>
      router.push(`/plateforme/factures/${nouvelle.id}`),
  });
  const gerer = peut("saas.billing.manage");
  const ouverte = facture.status === "issued" || facture.status === "partially_paid";
  const { libelle, ton, icone } = apparenceFacture(facture);
  const fermer = () => setPanneau(null);
  return (
    <>
      <EntetePage
        titre={`Facture ${facture.number}`}
        contexte={[
          facture.tenant.name,
          ton && icone ? (
            <StatusBadge key="statut" tone={ton} icon={icone}>
              {libelle}
            </StatusBadge>
          ) : (
            libelle
          ),
        ]}
        actions={
          gerer ? (
            <>
              {ouverte ? (
                <Button onClick={() => setPanneau("reglement")}>
                  Enregistrer un règlement
                </Button>
              ) : null}
              <MenuActions
                contour
                libelle="Autres actions sur la facture"
                actions={[
                  facture.credited_minor < facture.amount_minor && {
                    libelle: "Émettre un avoir",
                    icone: FileMinus,
                    surChoix: () => setPanneau("avoir"),
                  },
                  facture.status === "void" && {
                    libelle: "Émettre une nouvelle facture",
                    icone: FilePlus,
                    surChoix: () => reemettre.mutate(),
                  },
                ]}
              />
            </>
          ) : null
        }
      />
      <EchecEcriture erreur={reemettre.error} />
      <DetailFacture
        facture={facture}
        racine="/platform"
        commandes={
          <BoutonPdf
            chemin={`${CHEMIN_FACTURES}/${facture.id}/pdf`}
            nomFichier={`facture-${facture.number}.pdf`}
            libelle="Télécharger la facture"
          />
        }
      />
      <Sheet open={panneau !== null} onOpenChange={(v) => !v && fermer()}>
        <SheetContent
          titre={
            panneau === "avoir" ? "Émettre un avoir" : "Enregistrer un règlement"
          }
          description={`Facture ${facture.number}, ${facture.tenant.name}`}
        >
          {panneau === "reglement" ? (
            <FormulaireReglement facture={facture} surFin={fermer} />
          ) : panneau === "avoir" ? (
            <FormulaireAvoir facture={facture} surFin={fermer} />
          ) : null}
        </SheetContent>
      </Sheet>
    </>
  );
}

export function FicheFacture({ id }: { id: string }) {
  const lecture = useLecture<FactureARegler>(`${CHEMIN_FACTURES}/${id}`);
  return (
    <CorpsPage largeur="fiche">
      {lecture.data ? null : <EntetePage titre="Facture" />}
      <EtatLecture
        lecture={lecture}
        titreErreur="La facture n'a pas pu être chargée."
      >
        {(facture) => <Contenu facture={facture} />}
      </EtatLecture>
    </CorpsPage>
  );
}
