"use client";

/**
 * Dépenses de la plateforme et résultat (FR-SAAS-007, UC-SAS-008), réservés au
 * super-comptable. Une dépense ne s'efface pas : une écriture inverse l'annule. Les
 * dollars et les francs ne s'additionnent jamais.
 */

import * as React from "react";
import { ChevronDown, FileText, Plus, Sheet as Tableur, Undo2 } from "lucide-react";
import { useSearchParams } from "next/navigation";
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
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { AlerteErreur } from "@/components/patterns/alerte";
import { ChiffresCles } from "@/components/patterns/chiffres-cles";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuFiltre, TableauListe, useListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage, SectionPage } from "@/components/patterns/page";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { motifRequis } from "@/features/abonnements/fiche-abonnement";
import {
  CATEGORIES_DEPENSE,
  CHEMIN_DEPENSES,
  CHEMIN_RESULTAT,
  type CategorieDepense,
  type DepensePlateforme,
  type ResultatPlateforme,
} from "@/features/plateforme/donnees";
import { telecharger, type EchecApi } from "@/lib/api/client";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import {
  aujourdhui,
  enUniteMineure,
  formatDate,
  formatMontant,
  type Currency,
} from "@/lib/format";
import { remplacerParametres } from "@/lib/navigation/url";
import { usePermissions } from "@/lib/session";

const CATEGORIES = Object.entries(CATEGORIES_DEPENSE).map(([valeur, libelle]) => ({
  valeur,
  libelle,
}));
const DEVISES = [
  { valeur: "USD", libelle: "USD" },
  { valeur: "CDF", libelle: "CDF" },
];

/** « 2026-03 » décalé de `mois` : le calcul se fait sur des entiers, sans fuseau. */
function decaler(mois: string, ecart: number): string {
  const [annee = 0, rang = 1] = mois.split("-").map(Number);
  const total = annee * 12 + (rang - 1) + ecart;
  return `${Math.floor(total / 12)}-${String((total % 12) + 1).padStart(2, "0")}`;
}

const PERIODES = {
  annee: "Cette année",
  douze: "Douze derniers mois",
  precedente: "L'année dernière",
} as const;
type Periode = keyof typeof PERIODES;

/** Bornes d'une période, en mois, au calendrier de Kinshasa. */
export function bornes(periode: Periode, jour = aujourdhui()): { from: string; to: string } {
  const mois = jour.slice(0, 7);
  const annee = Number(jour.slice(0, 4));
  switch (periode) {
    case "douze":
      return { from: decaler(mois, -11), to: mois };
    case "precedente":
      return { from: `${annee - 1}-01`, to: `${annee - 1}-12` };
    default:
      return { from: `${annee}-01`, to: `${annee}-12` };
  }
}

const NOMS_MOIS = new Intl.DateTimeFormat("fr-FR", {
  month: "long",
  year: "numeric",
  timeZone: "UTC",
});

/** « mars 2026 » pour « 2026-03 ». */
function nomMois(mois: string): string {
  return NOMS_MOIS.format(new Date(`${mois}-01T00:00:00Z`));
}

function MenuExport({ from, to }: { from: string; to: string }) {
  const [enCours, setEnCours] = React.useState(false);
  const [echec, setEchec] = React.useState<EchecApi | null>(null);
  async function exporter(format: "pdf" | "csv") {
    setEnCours(true);
    setEchec(null);
    const resultat = await telecharger(
      `${CHEMIN_RESULTAT}/${format}`,
      `resultat-${from}-${to}.${format}`,
      { parametres: { from, to } },
    );
    setEnCours(false);
    if (!resultat.ok) setEchec(resultat);
  }
  return (
    <div className="flex flex-col items-end gap-2">
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <Button variant="secondary" loading={enCours} loadingText="Préparation…">
            Exporter
            <ChevronDown aria-hidden="true" className="size-4" />
          </Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem onSelect={() => void exporter("pdf")}>
            <FileText aria-hidden="true" strokeWidth={1.75} />
            Document PDF
          </DropdownMenuItem>
          <DropdownMenuItem onSelect={() => void exporter("csv")}>
            <Tableur aria-hidden="true" strokeWidth={1.75} />
            Fichier CSV
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      {echec ? (
        <AlerteErreur titre={echec.message} requestId={echec.requestId} />
      ) : null}
    </div>
  );
}

const nomDevise = (devise: Currency) =>
  devise === "USD" ? "dollars" : "francs congolais";

/** Une devise : ses mois, leur total, et où va l'argent. */
function ResultatDevise({
  devise,
}: {
  devise: ResultatPlateforme["currencies"][number];
}) {
  const montant = (mineur: number) => formatMontant(mineur, devise.currency);
  return (
    <SectionPage titre={`En ${nomDevise(devise.currency)}`}>
      <Tableau
        legende={`Résultat par mois, en ${devise.currency}`}
        lignes={devise.months}
        cle={(ligne) => ligne.month}
        total={{
          libelle: "Total",
          cellules: {
            invoiced: montant(devise.invoiced_minor),
            collected: montant(devise.collected_minor),
            spent: montant(devise.spent_minor),
            result: montant(devise.result_minor),
          },
        }}
        colonnes={[
          { cle: "month", titre: "Mois", rendu: (l) => nomMois(l.month) },
          {
            cle: "invoiced",
            titre: "Facturé",
            alignement: "droite",
            mobile: "precision",
            rendu: (l) => montant(l.invoiced_minor),
          },
          {
            cle: "collected",
            titre: "Encaissé",
            alignement: "droite",
            mobile: "precision",
            rendu: (l) => montant(l.collected_minor),
          },
          {
            cle: "spent",
            titre: "Dépensé",
            alignement: "droite",
            mobile: "precision",
            rendu: (l) => montant(l.spent_minor),
          },
          {
            cle: "result",
            titre: "Résultat",
            alignement: "droite",
            mobile: "valeur",
            rendu: (l) => (
              <span className={l.result_minor < 0 ? "text-danger" : undefined}>
                {montant(l.result_minor)}
              </span>
            ),
          },
        ]}
      />
      {devise.spent_by_category.length > 0 ? (
        <Tableau
          legende={`Dépenses par catégorie, en ${devise.currency}`}
          lignes={devise.spent_by_category}
          cle={(ligne) => ligne.category}
          colonnes={[
            {
              cle: "category",
              titre: "Catégorie",
              rendu: (l) => CATEGORIES_DEPENSE[l.category],
            },
            {
              cle: "amount",
              titre: "Dépensé",
              alignement: "droite",
              mobile: "valeur",
              rendu: (l) => montant(l.amount_minor),
            },
          ]}
        />
      ) : null}
    </SectionPage>
  );
}

function Resultat() {
  const { peut } = usePermissions();
  const recherche = useSearchParams();
  const demandee = recherche.get("periode") ?? "annee";
  const periode = (demandee in PERIODES ? demandee : "annee") as Periode;
  const { from, to } = bornes(periode);
  const lecture = useLecture<ResultatPlateforme>(CHEMIN_RESULTAT, {
    parametres: { from, to },
  });
  return (
    <div className="flex flex-col gap-8">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <MenuFiltre
          filtre={{
            cle: "periode",
            libelle: "Période",
            options: Object.entries(PERIODES).map(([valeur, libelle]) => ({
              valeur,
              libelle,
            })),
          }}
          valeur={periode === "annee" ? "" : periode}
          surChangement={(valeur) => remplacerParametres({ periode: valeur })}
        />
        {peut("saas.report.export") ? <MenuExport from={from} to={to} /> : null}
      </div>
      <EtatLecture
        lecture={lecture}
        titreErreur="Le résultat n'a pas pu être calculé."
        estVide={({ currencies }) => currencies.length === 0}
        vide={
          <EmptyState
            title="Rien n'a été facturé, encaissé ni dépensé sur cette période."
            description="Choisissez une autre période, ou enregistrez une dépense."
          />
        }
      >
        {({ currencies }) => (
          <div className="flex flex-col gap-10">
            {/* Un chiffre par devise, jamais leur somme. */}
            <ChiffresCles
              chiffres={currencies.map(
                ({ currency, collected_minor, spent_minor, result_minor }) => ({
                  libelle: `Résultat en ${nomDevise(currency)}`,
                  valeur: formatMontant(result_minor, currency),
                  contexte: `${formatMontant(collected_minor, currency)} encaissés, ${formatMontant(spent_minor, currency)} dépensés`,
                }),
              )}
            />
            {currencies.map((devise) => (
              <ResultatDevise key={devise.currency} devise={devise} />
            ))}
            <p className="text-small text-texte-2">
              Facturé : factures émises, moins les avoirs. Encaissé : règlements, dans
              la devise reçue. Dépensé : dépenses, moins celles annulées. Résultat :
              encaissé moins dépensé.
            </p>
          </div>
        )}
      </EtatLecture>
    </div>
  );
}

const schemaDepense = z
  .object({
    category: choixRequis("Choisissez la catégorie."),
    beneficiary: texteRequis("Indiquez qui a été payé.", 150),
    currency: z.string(),
    amount: z.string(),
    spent_on: dateRequise("Indiquez la date de la dépense."),
    reference: texteOptionnel(120),
    reason: motifRequis,
  })
  .refine(
    ({ amount, currency }) => (enUniteMineure(amount, currency as Currency) ?? 0) > 0,
    {
      path: ["amount"],
      message: "Indiquez un montant valide ; les francs n'ont pas de centimes.",
    },
  );

const INVALIDE = [CHEMIN_DEPENSES, CHEMIN_RESULTAT];

function FormulaireDepense({ surFin }: { surFin: () => void }) {
  const formulaire = useFormulaire({
    schema: schemaDepense,
    valeurs: {
      category: "",
      beneficiary: "",
      currency: "USD",
      amount: "",
      spent_on: aujourdhui(),
      reference: "",
      reason: "",
    },
  });
  const devise = useWatch({ control: formulaire.control, name: "currency" }) as Currency;
  const enregistrer = useEcriture<z.output<typeof schemaDepense>, DepensePlateforme>({
    chemin: CHEMIN_DEPENSES,
    corps: ({ amount, ...saisie }) => ({
      ...saisie,
      amount_minor: enUniteMineure(amount, saisie.currency as Currency),
    }),
    idempotente: true,
    invalide: INVALIDE,
    succes: (depense) => `Dépense ${depense.number} enregistrée.`,
    apresSucces: surFin,
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={enregistrer.mutateAsync}
      correspondances={{ amount_minor: "amount" }}
    >
      <ChampChoix nom="category" libelle="Catégorie" options={CATEGORIES} />
      <ChampTexte nom="beneficiary" libelle="Bénéficiaire" maxLength={150} />
      <ChampSegmente nom="currency" libelle="Devise payée" segments={DEVISES} />
      <ChampMontant nom="amount" libelle="Montant" devise={devise} />
      <ChampDate nom="spent_on" libelle="Date de la dépense" max={aujourdhui()} />
      <ChampTexte
        nom="reference"
        libelle="Référence"
        aide="Numéro de facture ou de transaction."
        maxLength={120}
        facultatif
      />
      <ChampZoneTexte nom="reason" libelle="Motif" lignes={2} />
      <ActionsFormulaire libelle="Enregistrer la dépense" surAnnulation={surFin} />
    </Formulaire>
  );
}

const schemaAnnulation = z.object({ reason: motifRequis });

function FormulaireAnnulation({
  depense,
  surFin,
}: {
  depense: DepensePlateforme;
  surFin: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaAnnulation,
    valeurs: { reason: "" },
  });
  const annuler = useEcriture<
    z.output<typeof schemaAnnulation>,
    { reversal: DepensePlateforme }
  >({
    chemin: `${CHEMIN_DEPENSES}/${depense.id}/reverse`,
    idempotente: true,
    invalide: INVALIDE,
    succes: ({ reversal }) => `Dépense annulée par l'écriture ${reversal.number}.`,
    apresSucces: surFin,
  });
  return (
    <Formulaire formulaire={formulaire} surEnvoi={annuler.mutateAsync}>
      <p className="text-small text-texte-2">
        {formatMontant(depense.amount_minor, depense.currency)} payés à{" "}
        {depense.beneficiary}. Une écriture inverse du même montant, datée
        d&apos;aujourd&apos;hui, annule la dépense ; les deux restent visibles.
      </p>
      <ChampZoneTexte nom="reason" libelle="Motif de l'annulation" lignes={3} />
      <ActionsFormulaire libelle="Annuler la dépense" surAnnulation={surFin} />
    </Formulaire>
  );
}

/** Ce qui distingue une dépense de son annulation. */
function precisionDepense(depense: DepensePlateforme): string {
  if (depense.reverses) return `Annule ${depense.reverses.number}. ${depense.reason}`;
  if (depense.reversed_by) {
    return `Annulée par ${depense.reversed_by.number}. ${depense.reversed_by.reason}`;
  }
  return depense.reason;
}

type Panneau = { type: "nouvelle" } | { type: "annuler"; depense: DepensePlateforme };

function Depenses() {
  const [panneau, setPanneau] = React.useState<Panneau | null>(null);
  const fermer = () => setPanneau(null);
  const liste = useListe<DepensePlateforme>(CHEMIN_DEPENSES, {
    filtres: ["category", "currency"],
    tri: { cle: "spent_on", sens: "desc" },
  });
  const nouvelle = (
    <Button onClick={() => setPanneau({ type: "nouvelle" })}>
      <Plus aria-hidden="true" className="size-4.5" />
      Enregistrer une dépense
    </Button>
  );
  return (
    <>
      <TableauListe
        liste={liste}
        legende="Dépenses de la plateforme"
        entite={{ singulier: "dépense", pluriel: "dépenses" }}
        recherche="Numéro, bénéficiaire, référence"
        // Tant que la liste charge, la place du bouton n'est pas connue : s'il se
        // déplaçait sous le pointeur, le clic serait perdu.
        commandes={liste.lecture.data ? nouvelle : null}
        filtres={[
          { cle: "category", libelle: "Catégorie", options: CATEGORIES },
          { cle: "currency", libelle: "Devise", options: DEVISES },
        ]}
        cle={(depense) => depense.id}
        colonnes={[
          {
            cle: "beneficiary",
            titre: "Bénéficiaire",
            triable: true,
            rendu: (depense) => (
              <span className="flex flex-col">
                <span className="font-medium">{depense.beneficiary}</span>
                <span className="text-caption text-texte-2">
                  {precisionDepense(depense)}
                </span>
              </span>
            ),
          },
          { cle: "number", titre: "Numéro", rendu: (depense) => depense.number },
          {
            cle: "category",
            titre: "Catégorie",
            rendu: (depense) =>
              CATEGORIES_DEPENSE[depense.category as CategorieDepense],
          },
          {
            cle: "reference",
            titre: "Référence",
            mobile: "precision",
            rendu: (depense) => depense.reference ?? "—",
          },
          {
            cle: "recorded_by",
            titre: "Saisie par",
            mobile: "precision",
            rendu: (depense) => depense.recorded_by,
          },
          {
            cle: "spent_on",
            titre: "Date",
            triable: true,
            rendu: (depense) => formatDate(depense.spent_on),
          },
          {
            cle: "amount",
            titre: "Montant",
            alignement: "droite",
            triable: true,
            mobile: "valeur",
            rendu: (depense) => formatMontant(depense.amount_minor, depense.currency),
          },
        ]}
        actions={(depense) =>
          depense.reverses || depense.reversed_by ? null : (
            <MenuActions
              libelle={`Actions pour la dépense ${depense.number}`}
              actions={[
                {
                  libelle: "Annuler la dépense",
                  icone: Undo2,
                  destructive: true,
                  surChoix: () => setPanneau({ type: "annuler", depense }),
                },
              ]}
            />
          )
        }
        vide={
          <EmptyState
            title="Aucune dépense n'est encore enregistrée."
            description="Hébergement, SMS, salaires : saisissez ce que la plateforme paie pour lire son résultat."
            action={nouvelle}
          />
        }
      />
      <Sheet open={panneau !== null} onOpenChange={(ouvert) => !ouvert && fermer()}>
        <SheetContent
          titre={
            panneau?.type === "annuler"
              ? "Annuler la dépense"
              : "Enregistrer une dépense"
          }
          description={
            panneau?.type === "annuler" ? panneau.depense.number : undefined
          }
        >
          {panneau?.type === "nouvelle" ? (
            <FormulaireDepense surFin={fermer} />
          ) : panneau?.type === "annuler" ? (
            <FormulaireAnnulation depense={panneau.depense} surFin={fermer} />
          ) : null}
        </SheetContent>
      </Sheet>
    </>
  );
}

export function EcranResultat() {
  return (
    <CorpsPage>
      <EntetePage titre="Dépenses et résultat" />
      <Onglets
        libelle="Dépenses et résultat"
        onglets={[
          { cle: "resultat", libelle: "Résultat", contenu: <Resultat /> },
          { cle: "depenses", libelle: "Dépenses", contenu: <Depenses /> },
        ]}
      />
    </CorpsPage>
  );
}
