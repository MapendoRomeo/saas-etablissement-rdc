"use client";

/** Facturation de la plateforme (UX-PLT-06) : factures et taux de change. */

import * as React from "react";
import { ArrowLeftRight } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampTexte,
  Formulaire,
  decimalRequis,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau, type Colonne } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcheances } from "@/features/abonnements/abonnements";
import {
  apparenceFacture,
  type EncaisseDevise,
  type FacturePlateforme,
  type TauxPlateforme,
  type TotalDevise,
} from "@/features/abonnements/types";
import { FiltrePose } from "@/features/plateforme/filtre-pose";
import { useEcriture, useLecture, type PageApi } from "@/lib/api/requetes";
import {
  formatDate,
  formatDateHeure,
  formatDecimal,
  formatMontant,
} from "@/lib/format";
import { usePermissions } from "@/lib/session";

export const CHEMIN_FACTURES = "/platform/invoices";
export const CHEMIN_TAUX = `${CHEMIN_FACTURES}/exchange-rates`;

export type TauxEtHistorique = {
  current: TauxPlateforme | null;
  items: TauxPlateforme[];
  /** Taux rendus au plus, les derniers d'abord. */
  limit: number;
};

export function StatutFactureLigne({
  facture,
}: {
  facture: Pick<FacturePlateforme, "status" | "overdue">;
}) {
  const { libelle, ton, icone } = apparenceFacture(facture);
  return (
    <Statut ton={ton} icone={icone}>
      {libelle}
    </Statut>
  );
}

const COLONNE_NUMERO: Colonne<FacturePlateforme> = {
  cle: "number",
  titre: "Numéro",
  rendu: (f) => f.number,
};

const COLONNES_SUITE: readonly Colonne<FacturePlateforme>[] = [
  {
    cle: "period",
    titre: "Période",
    secondaire: true,
    mobile: "masquee",
    rendu: (f) => `${formatDate(f.period_start)} – ${formatDate(f.period_end)}`,
  },
  {
    cle: "due_date",
    titre: "Échéance",
    rendu: (f) => (
      <>
        {/* Au téléphone, la colonne n'a plus de titre. */}
        <span className="md:hidden">échéance le </span>
        {formatDate(f.due_date)}
      </>
    ),
  },
  {
    cle: "amount",
    titre: "Montant",
    alignement: "droite",
    mobile: "masquee",
    rendu: (f) => formatMontant(f.amount_minor, f.currency),
  },
  {
    cle: "balance",
    titre: "Reste dû",
    alignement: "droite",
    mobile: "valeur",
    rendu: (f) => formatMontant(f.balance_minor, f.currency),
  },
  {
    cle: "status",
    titre: "Statut",
    rendu: (f) => <StatutFactureLigne facture={f} />,
  },
];

/** Colonnes d'une facture vue par l'établissement lui-même. */
export const COLONNES_FACTURE = [COLONNE_NUMERO, ...COLONNES_SUITE];

/** Celles que l'API sait trier, côté plateforme. */
const TRIABLES = new Set(["number", "tenant", "due_date", "amount", "balance"]);

const COLONNE_ECOLE: Colonne<FacturePlateforme> = {
  cle: "tenant",
  titre: "Établissement",
  rendu: (f) => f.tenant.name,
};

const COLONNES_PLATEFORME = [COLONNE_NUMERO, COLONNE_ECOLE, ...COLONNES_SUITE].map(
  (colonne) => ({ ...colonne, triable: TRIABLES.has(colonne.cle) }),
);

const schemaTaux = z.object({
  rate: decimalRequis("Indiquez le nombre de francs pour un dollar.", 9_999_999),
  source: texteRequis("Indiquez d'où vient ce taux.", 120),
});

/** Le taux saisi vaut aussitôt ; un ancien règlement garde le sien. */
export function PanneauTaux({ surFin }: { surFin: () => void }) {
  const lecture = useLecture<TauxEtHistorique>(CHEMIN_TAUX);
  const { peut } = usePermissions();
  const formulaire = useFormulaire({
    schema: schemaTaux,
    valeurs: { rate: "", source: "" },
  });
  const saisir = useEcriture<z.output<typeof schemaTaux>, TauxPlateforme>({
    chemin: CHEMIN_TAUX,
    invalide: [CHEMIN_TAUX],
    succes: "Taux enregistré.",
    apresSucces: surFin,
  });
  return (
    <div className="flex flex-col gap-8">
      {peut("saas.billing.manage") ? (
        <Formulaire formulaire={formulaire} surEnvoi={saisir.mutateAsync}>
          <ChampTexte
            nom="rate"
            libelle="Francs congolais pour 1 USD"
            inputMode="decimal"
            aide="Ce taux s'applique dès maintenant aux nouveaux règlements en francs."
          />
          <ChampTexte
            nom="source"
            libelle="Source"
            placeholder="Banque centrale du Congo"
          />
          <ActionsFormulaire
            libelle="Enregistrer le taux"
            surAnnulation={surFin}
          />
        </Formulaire>
      ) : null}
      <SectionPage titre="Taux précédents">
        <EtatLecture
          lecture={lecture}
          titreErreur="Les taux n'ont pas pu être chargés."
          estVide={({ items }) => items.length === 0}
          vide={
            <p className="text-small text-texte-2">
              Aucun taux n&apos;a encore été saisi.
            </p>
          }
        >
          {({ items, limit }) => (
            <div className="flex flex-col gap-3">
              <Tableau
                legende="Taux de change de la plateforme"
                lignes={items}
                cle={(taux) => taux.id}
                colonnes={[
                  {
                    cle: "date",
                    titre: "Date d'effet",
                    rendu: (taux) => formatDateHeure(taux.effective_at),
                  },
                  {
                    cle: "source",
                    titre: "Source",
                    rendu: (taux) => taux.source,
                  },
                  {
                    cle: "rate",
                    titre: "1 USD",
                    alignement: "droite",
                    mobile: "valeur",
                    rendu: (taux) => `${formatDecimal(taux.rate)} CDF`,
                  },
                ]}
              />
              {items.length >= limit ? (
                <p className="text-small text-texte-2">
                  Seuls les {limit} derniers taux sont affichés. Un règlement
                  garde le sien, même plus ancien.
                </p>
              ) : null}
            </div>
          )}
        </EtatLecture>
      </SectionPage>
    </div>
  );
}

function contexteTotaux(page: PageFactures | undefined) {
  if (!page) return undefined;
  const { currency_totals: totaux, collected: encaisse } = page;
  // Une somme par devise : on n'additionne jamais des dollars et des francs.
  return [
    ...(totaux.length === 0
      ? ["Aucune somme en attente"]
      : totaux.flatMap(({ currency, outstanding_minor, overdue_minor }) => [
          `${formatMontant(outstanding_minor, currency)} à recevoir`,
          overdue_minor > 0
            ? `dont ${formatMontant(overdue_minor, currency)} en retard`
            : null,
        ])),
    ...encaisse.map(
      ({ currency, amount_minor }) =>
        `${formatMontant(amount_minor, currency)} encaissés ce mois-ci`,
    ),
  ];
}

type PageFactures = PageApi<FacturePlateforme> & {
  currency_totals: TotalDevise[];
  collected: EncaisseDevise[];
};

export function EcranFactures() {
  const { peut } = usePermissions();
  const [taux, setTaux] = React.useState(false);
  const echeances = useEcheances();
  const liste = useListe<FacturePlateforme>(CHEMIN_FACTURES, {
    filtres: ["status", "overdue", "tenant_id"],
  });
  return (
    <CorpsPage>
      <EntetePage
        titre="Facturation"
        contexte={contexteTotaux(liste.lecture.data as PageFactures | undefined)}
        actions={
          // Au téléphone, le second bouton passe à la ligne.
          <div className="flex max-w-[calc(100vw-2rem)] flex-wrap items-center gap-2">
            {peut("saas.billing.manage") ? echeances.bouton : null}
            <Button variant="secondary" onClick={() => setTaux(true)}>
              <ArrowLeftRight aria-hidden="true" className="size-4.5" />
              Taux de change
            </Button>
          </div>
        }
      />
      {echeances.echec}
      {liste.valeurs.tenant_id ? (
        <FiltrePose
          libelle="École"
          valeur={liste.lecture.data?.items[0]?.tenant.name ?? "celle choisie"}
          surRetrait={() => liste.modifier({ tenant_id: null })}
        />
      ) : null}
      <TableauListe
        liste={liste}
        legende="Factures de la plateforme"
        entite={{ singulier: "facture", pluriel: "factures" }}
        recherche="Numéro ou établissement"
        filtres={[
          {
            cle: "status",
            libelle: "Statut",
            options: [
              { valeur: "issued", libelle: "À régler" },
              { valeur: "partially_paid", libelle: "Réglée en partie" },
              { valeur: "paid", libelle: "Réglée" },
              { valeur: "void", libelle: "Annulée" },
            ],
          },
          {
            cle: "overdue",
            libelle: "Retard",
            options: [{ valeur: "true", libelle: "En retard" }],
          },
        ]}
        cle={(facture) => facture.id}
        href={(facture) => `/plateforme/factures/${facture.id}`}
        colonnes={COLONNES_PLATEFORME}
        vide={
          <EmptyState
            title="Aucune facture n'a encore été émise."
            description="La première est émise à la souscription d'une offre payante, puis à chaque période."
          />
        }
      />
      <Sheet open={taux} onOpenChange={setTaux}>
        <SheetContent
          titre="Taux de change"
          description="Taux de la plateforme, distinct de celui de chaque école."
        >
          <PanneauTaux surFin={() => setTaux(false)} />
        </SheetContent>
      </Sheet>
    </CorpsPage>
  );
}
