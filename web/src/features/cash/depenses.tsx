"use client";

/** Dépenses (US-13-03) : saisie, approbation par un autre, paiement. */

import * as React from "react";
import Link from "next/link";
import { useWatch } from "react-hook-form";
import { Plus } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampDate,
  ChampMontant,
  ChampSegmente,
  ChampTexte,
  Formulaire,
  choixRequis,
  dateRequise,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { APLATS, aplatDe } from "@/components/patterns/aplats";
import { ChiffresCles } from "@/components/patterns/chiffres-cles";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { TableauListe, useListe } from "@/components/patterns/liste";
import {
  CorpsPage,
  EntetePage,
  ListeDefinitions,
} from "@/components/patterns/page";
import { Button } from "@/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import {
  aujourdhui,
  enSaisie,
  enUniteMineure,
  formatDate,
  formatDateHeure,
  formatMontant,
  type Currency,
} from "@/lib/format";
import { SiPermission, usePermissions, useSession } from "@/lib/session";
import { cn } from "@/lib/utils";
import { DocumentsLies } from "@/features/documents/documents-lies";
import { anneeClose } from "@/features/finance/affichage";
import {
  DEPENSES,
  DEVISES,
  EtatDepense,
  phraseMontants,
  phraseTaux,
} from "@/features/cash/affichage";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import { DialogueMotif } from "@/features/cash/motif";
import { convertir } from "@/features/cash/repartition";
import type {
  Caisse,
  CategorieDepense,
  Depense,
  PageDepenses,
  StatutDepense,
  TauxApplique,
} from "@/features/cash/types";
import {
  FormulaireVersement,
  type SaisieVersement,
} from "@/features/cash/versement";
import { MontantsParDevise, pluriel } from "@/features/finance/affichage";
import { MontantGeant, aplatDevise } from "@/features/finance/montants";

type Panneau =
  | { type: "creer" }
  | { type: "voir" | "modifier" | "payer" | "refuser" | "contre-passer"; depense: Depense };

/** Une rubrique garde sa couleur, comme une matière. */
function Rubrique({ nom }: { nom: string }) {
  return (
    <span
      className={cn(
        "inline-flex h-7 max-w-full items-center rounded-full px-2.5 text-caption font-semibold",
        APLATS[aplatDe(nom)],
      )}
    >
      <span className="truncate">{nom}</span>
    </span>
  );
}

/** Le chemin d'une dépense : à approuver, à payer, payée. */
const ETAPES = [
  { statut: "submitted", libelle: "À approuver", aplat: "peche" },
  { statut: "approved", libelle: "À payer", aplat: "ciel" },
  { statut: "paid", libelle: "Payées", aplat: "menthe" },
] as const;

function EtapesDepenses({ totaux }: { totaux: PageDepenses["totals"] }) {
  return (
    <ChiffresCles
      chiffres={ETAPES.map(({ statut, libelle, aplat }) => {
        const lignes = totaux.filter((total) => total.status === statut);
        const nombre = lignes.reduce((somme, total) => somme + total.count, 0);
        return {
          libelle,
          aplat,
          href: nombre > 0 ? `/finances/depenses?status=${statut}` : undefined,
          valeur: (
            <MontantsParDevise
              className="text-title text-current"
              vide="Rien"
              montants={lignes.map((total) => ({
                currency: total.currency,
                montant: total.amount_minor,
              }))}
            />
          ),
          contexte: pluriel(nombre, "dépense"),
        };
      })}
    />
  );
}

export function EcranDepenses() {
  const liste = useListe<Depense>("/finance/expenses", {
    filtres: ["status", "category_id", "currency"],
  });
  const categories = useLecture<{ items: CategorieDepense[] }>(
    "/finance/expense-categories",
  );
  const [panneau, setPanneau] = React.useState<Panneau | null>(null);
  const fermer = () => setPanneau(null);
  const page = liste.lecture.data as PageDepenses | undefined;
  const payees = page?.totals.filter((total) => total.status === "paid");
  const nouvelle = (variante: "primary" | "secondary") => (
    <SiPermission code="expense.manage">
      <Button variant={variante} onClick={() => setPanneau({ type: "creer" })}>
        <Plus aria-hidden="true" className="size-4.5" />
        Saisir une dépense
      </Button>
    </SiPermission>
  );
  return (
    <CorpsPage>
      <EntetePage titre="Dépenses" actions={nouvelle("primary")} />
      {!liste.filtree && page && page.totals.length > 0 ? (
        <EtapesDepenses totaux={page.totals} />
      ) : null}
      {liste.filtree && payees && payees.length > 0 ? (
        <p className="text-headline" role="status">
          <span className="text-texte-2">Total payé sur cette sélection : </span>
          <span className="font-semibold tabular">{phraseMontants(payees)}</span>
        </p>
      ) : null}
      <TableauListe
        liste={liste}
        legende="Dépenses de l'établissement"
        entite={{ singulier: "dépense", pluriel: "dépenses" }}
        recherche="Numéro, fournisseur, objet"
        filtres={[
          {
            cle: "status",
            libelle: "Statut",
            options: (Object.keys(DEPENSES) as StatutDepense[]).map((statut) => ({
              valeur: statut,
              libelle: DEPENSES[statut].libelle,
            })),
          },
          {
            cle: "category_id",
            libelle: "Catégorie",
            options: (categories.data?.items ?? []).map((c) => ({
              valeur: c.id,
              libelle: c.name,
            })),
          },
          { cle: "currency", libelle: "Devise", options: DEVISES },
        ]}
        cle={(d) => d.id}
        colonnes={[
          {
            cle: "description",
            titre: "Objet",
            rendu: (d) => (
              <>
                <button
                  type="button"
                  onClick={() => setPanneau({ type: "voir", depense: d })}
                  className="text-left font-medium hover:underline"
                >
                  {d.description}
                </button>
                {/* Avant 1280 px, le bénéficiaire n'a pas la place d'une colonne. */}
                {d.vendor ? (
                  <span className="hidden text-caption text-texte-2 md:max-xl:block">
                    Bénéficiaire : {d.vendor}
                  </span>
                ) : null}
              </>
            ),
          },
          {
            cle: "number",
            titre: "Numéro",
            triable: true,
            rendu: (d) => d.number,
            className: "font-mono",
          },
          {
            cle: "expense_date",
            titre: "Date",
            triable: true,
            rendu: (d) => formatDate(d.expense_date),
          },
          {
            cle: "vendor",
            titre: "Bénéficiaire",
            mobile: "precision",
            className: "hidden xl:table-cell",
            rendu: (d) => d.vendor ?? "—",
          },
          {
            cle: "category",
            titre: "Catégorie",
            mobile: "precision",
            rendu: (d) => <Rubrique nom={d.category.name} />,
          },
          {
            cle: "status",
            titre: "Statut",
            mobile: "valeur",
            rendu: (d) => <EtatDepense statut={d.status} />,
          },
          {
            cle: "amount_minor",
            titre: "Montant",
            triable: true,
            alignement: "droite",
            mobile: "valeur",
            rendu: (d) => formatMontant(d.amount_minor, d.currency),
          },
        ]}
        vide={
          <EmptyState
            title="Aucune dépense n'est encore saisie."
            description="Une dépense est approuvée par une autre personne avant d'être payée."
            action={nouvelle("secondary")}
          />
        }
      />
      <Sheet
        open={
          panneau !== null &&
          panneau.type !== "refuser" &&
          panneau.type !== "contre-passer"
        }
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
      >
        {panneau ? (
          <ContenuPanneau
            panneau={panneau}
            surFin={fermer}
            surChoix={(type, depense) => setPanneau({ type, depense })}
          />
        ) : null}
      </Sheet>
      {panneau?.type === "refuser" ? (
        <RefusDepense depense={panneau.depense} surFin={fermer} />
      ) : null}
      {panneau?.type === "contre-passer" ? (
        <ContrePassation depense={panneau.depense} surFin={fermer} />
      ) : null}
    </CorpsPage>
  );
}

function ContenuPanneau({
  panneau,
  surFin,
  surChoix,
}: {
  panneau: Panneau;
  surFin: () => void;
  surChoix: (
    type: "modifier" | "payer" | "refuser" | "contre-passer",
    depense: Depense,
  ) => void;
}) {
  if (panneau.type === "creer") {
    return (
      <SheetContent titre="Saisir une dépense">
        <FormulaireDepense depense={null} surFin={surFin} />
      </SheetContent>
    );
  }
  const { depense } = panneau;
  if (panneau.type === "modifier") {
    return (
      <SheetContent titre={`Modifier ${depense.number}`}>
        <FormulaireDepense depense={depense} surFin={surFin} />
      </SheetContent>
    );
  }
  if (panneau.type === "payer") {
    return (
      <SheetContent
        titre="Payer la dépense"
        description={`${depense.number}, ${depense.vendor ?? depense.description}`}
      >
        <Paiement depense={depense} surFin={surFin} />
      </SheetContent>
    );
  }
  return (
    <SheetContent titre={depense.description} description={depense.number}>
      <FicheDepense
        depense={depense}
        surFin={surFin}
        surChoix={(type) => surChoix(type, depense)}
      />
    </SheetContent>
  );
}

const phraseSoumise = (depense: Depense) =>
  depense.approvals_required === 2
    ? "Dépense soumise. Deux personnes doivent l'approuver."
    : "Dépense soumise à approbation.";

function FicheDepense({
  depense: d,
  surFin,
  surChoix,
}: {
  depense: Depense;
  surFin: () => void;
  surChoix: (type: "modifier" | "payer" | "refuser" | "contre-passer") => void;
}) {
  const gerer = usePermissions().peut("expense.manage");
  const moi = useSession().user.id;
  const auteur = moi === d.created_by?.user_id;
  // Au-delà du montant choisi par l'école, deux personnes approuvent.
  const deuxAccords = d.approvals_required === 2;
  const premierAccord = d.first_approved_by ?? null;
  const dejaApprouvee = moi === premierAccord?.user_id;
  const close = anneeClose(d.year);
  const soumettre = useEcriture<void, Depense>({
    chemin: `/finance/expenses/${d.id}/submit`,
    corps: () => ({}),
    invalide: ["/finance"],
    succes: phraseSoumise,
    apresSucces: surFin,
  });
  const approuver = useEcriture<void, Depense>({
    chemin: `/finance/expenses/${d.id}/approve`,
    corps: () => ({}),
    invalide: ["/finance"],
    succes: (reponse) =>
      reponse.status === "approved"
        ? "Dépense approuvée."
        : "Premier accord enregistré. Une autre personne doit donner le second.",
    apresSucces: surFin,
  });
  const echec = soumettre.error ?? approuver.error;
  const decidable = d.status === "submitted" || d.status === "approved";
  const personne = (nom: string | null | undefined, date: string | null) =>
    `${nom ?? "—"}${date ? `, le ${formatDateHeure(date)}` : ""}`;
  return (
    <div className="flex flex-col gap-6">
      <div
        className={cn(
          "flex flex-col gap-2 rounded-xl p-6",
          d.status === "rejected" || d.status === "reversed"
            ? APLATS.brume
            : aplatDevise(d.currency),
        )}
      >
        <span className="text-small font-semibold">Montant</span>
        <MontantGeant mineur={d.amount_minor} devise={d.currency} taille={3} />
      </div>
      <ListeDefinitions
        elements={[
          { libelle: "Statut", valeur: <EtatDepense statut={d.status} /> },
          ...(d.exchange_rate
            ? [
                {
                  libelle: "Équivalent",
                  valeur: `${formatMontant(d.base_amount_minor, d.base_currency)} (${phraseTaux(d.exchange_rate)})`,
                },
              ]
            : []),
          { libelle: "Date", valeur: formatDate(d.expense_date) },
          { libelle: "Bénéficiaire", valeur: d.vendor },
          {
            libelle: "Catégorie",
            valeur: <Rubrique nom={d.category.name} />,
          },
          {
            libelle: "Saisie par",
            valeur: personne(d.created_by?.label, d.created_at),
          },
          ...(premierAccord
            ? [
                {
                  libelle: "Premier accord",
                  valeur: personne(premierAccord.label, d.first_approved_at ?? null),
                },
              ]
            : []),
          ...(d.decided_at
            ? [
                {
                  libelle:
                    d.status === "rejected"
                      ? "Refusée par"
                      : deuxAccords
                        ? "Second accord"
                        : "Approuvée par",
                  valeur: personne(d.decided_by?.label, d.decided_at),
                },
              ]
            : []),
          ...(d.decision_note
            ? [{ libelle: "Motif du refus", valeur: d.decision_note }]
            : []),
          ...(d.paid_at
            ? [
                {
                  libelle: "Payée par",
                  valeur: personne(d.paid_by?.label, d.paid_at),
                },
                {
                  libelle: "Mode",
                  valeur: [d.method?.name, d.cash_register?.name, d.reference]
                    .filter(Boolean)
                    .join(" · "),
                },
              ]
            : []),
          ...(d.reversed_at
            ? [
                {
                  libelle: "Contre-passée par",
                  valeur: `${personne(d.reversed_by?.label, d.reversed_at)} : ${d.reversal_reason ?? ""}`,
                },
              ]
            : []),
        ]}
      />
      <DocumentsLies type="expense" id={d.id} libelle={d.number} titre="Pièces" />
      {gerer && close && !["approved", "reversed"].includes(d.status) ? (
        <Alerte titre={`L'année ${d.year?.name} est clôturée`}>
          {d.status === "paid"
            ? "Cette dépense compte dans ses totaux : elle ne se corrige plus."
            : "Cette dépense ne peut plus être approuvée. Saisissez-la de nouveau dans l'année en cours."}
        </Alerte>
      ) : gerer && d.status === "submitted" && auteur ? (
        <Alerte
          titre={
            deuxAccords && !premierAccord
              ? "Deux autres personnes doivent approuver cette dépense."
              : "Une autre personne doit approuver cette dépense."
          }
        >
          Vous en êtes l&apos;auteur.
        </Alerte>
      ) : gerer && d.status === "submitted" && deuxAccords ? (
        <Alerte
          titre={
            dejaApprouvee
              ? "Une autre personne doit donner le second accord."
              : "Cette dépense demande l'accord de deux personnes."
          }
        >
          {dejaApprouvee
            ? "Vous avez donné le premier."
            : premierAccord
              ? `Le premier est donné par ${premierAccord.label ?? "une autre personne"} : le vôtre permettra de la payer.`
              : "Son montant dépasse celui que votre école a choisi."}
        </Alerte>
      ) : null}
      {echec ? <Alerte ton="danger" titre={echec.message} /> : null}
      {gerer ? (
        <div className="flex flex-wrap justify-end gap-2">
          {!close && auteur && (d.status === "draft" || d.status === "rejected") ? (
            <Button variant="secondary" onClick={() => surChoix("modifier")}>
              Modifier
            </Button>
          ) : null}
          {!close && auteur && d.status === "draft" ? (
            <Button
              loading={soumettre.isPending}
              loadingText="Envoi…"
              onClick={() => soumettre.mutate()}
            >
              Soumettre à approbation
            </Button>
          ) : null}
          {!auteur && decidable ? (
            <Button variant="danger" onClick={() => surChoix("refuser")}>
              Refuser
            </Button>
          ) : null}
          {!close && !auteur && !dejaApprouvee && d.status === "submitted" ? (
            <Button
              loading={approuver.isPending}
              loadingText="Approbation…"
              onClick={() => approuver.mutate()}
            >
              Approuver {formatMontant(d.amount_minor, d.currency)}
            </Button>
          ) : null}
          {d.status === "approved" ? (
            <Button onClick={() => surChoix("payer")}>Payer</Button>
          ) : null}
          {!close && d.status === "paid" ? (
            <Button variant="danger" onClick={() => surChoix("contre-passer")}>
              Corriger par une contre-écriture
            </Button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}

const schemaDepense = z
  .object({
    category_id: choixRequis("Choisissez une catégorie."),
    description: texteRequis("Indiquez l'objet de la dépense.", 500).min(
      3,
      "Indiquez l'objet de la dépense.",
    ),
    vendor: z.string().trim().max(150, "150 caractères au maximum."),
    amount_minor: z.string(),
    currency: z.enum(["USD", "CDF"]),
    expense_date: dateRequise("Indiquez la date de la dépense."),
  })
  .superRefine((saisie, contexte) => {
    const montant = enUniteMineure(saisie.amount_minor, saisie.currency);
    if (montant === null || montant <= 0) {
      contexte.addIssue({
        code: "custom",
        path: ["amount_minor"],
        message:
          saisie.currency === "CDF"
            ? "Indiquez un montant en francs, sans centimes."
            : "Indiquez un montant valide.",
      });
    }
  });

function FormulaireDepense({
  depense,
  surFin,
}: {
  depense: Depense | null;
  surFin: () => void;
}) {
  const categories = useLecture<{ items: CategorieDepense[] }>(
    "/finance/expense-categories",
  );
  return (
    <EtatLecture
      lecture={categories}
      estVide={({ items }) => !items.some((c) => c.active)}
      vide={
        <EmptyState
          title="Aucune catégorie de dépenses n'est active."
          description="Une dépense se range toujours dans une catégorie."
          action={
            <Button asChild variant="secondary">
              <Link href="/configuration/finances?onglet=encaissement">
                Ajouter une catégorie
              </Link>
            </Button>
          }
        />
      }
    >
      {({ items }) => (
        <SaisieDepense
          depense={depense}
          categories={items.filter(
            (c) => c.active || c.id === depense?.category.id,
          )}
          surFin={surFin}
        />
      )}
    </EtatLecture>
  );
}

function SaisieDepense({
  depense,
  categories,
  surFin,
}: {
  depense: Depense | null;
  categories: readonly CategorieDepense[];
  surFin: () => void;
}) {
  const reference = useSession().tenant.base_currency as Currency;
  const deviseInitiale = depense?.currency ?? reference;
  const formulaire = useFormulaire({
    schema: schemaDepense,
    valeurs: {
      category_id: depense?.category.id ?? "",
      description: depense?.description ?? "",
      vendor: depense?.vendor ?? "",
      amount_minor: depense ? enSaisie(depense.amount_minor, depense.currency) : "",
      currency: deviseInitiale,
      expense_date: depense?.expense_date ?? aujourdhui(),
    },
  });
  const saisie = useWatch({ control: formulaire.control });
  const devise = saisie.currency ?? deviseInitiale;
  const taux = useLecture<TauxApplique | { id: null; rate: null }>(
    devise === reference ? null : "/finance/exchange-rates/current",
    { parametres: { from: "USD", to: "CDF" } },
  );
  const applique = taux.data?.id ? (taux.data as TauxApplique) : null;
  const montant = enUniteMineure(saisie.amount_minor ?? "", devise);
  const enregistrer = useEcriture<
    z.output<typeof schemaDepense> & { submit: boolean },
    Depense
  >({
    methode: depense ? "PUT" : "POST",
    chemin: depense ? `/finance/expenses/${depense.id}` : "/finance/expenses",
    corps: ({ amount_minor, vendor, ...reste }) => ({
      ...reste,
      vendor: vendor || null,
      amount_minor: enUniteMineure(amount_minor, reste.currency),
      exchange_rate_id: devise === reference ? null : (applique?.id ?? null),
      ...(depense ? { version: depense.version } : {}),
    }),
    idempotente: !depense,
    invalide: ["/finance"],
    succes: (reponse) =>
      reponse.status === "submitted"
        ? phraseSoumise(reponse)
        : "Brouillon enregistré.",
    apresSucces: surFin,
  });
  // Entrée et le bouton principal soumettent ; seul l'autre bouton garde un
  // brouillon. L'intention se fixe à l'envoi, avant la validation asynchrone.
  const demandeBrouillon = React.useRef(false);
  const brouillon = React.useRef(false);
  return (
    <Formulaire
      formulaire={formulaire}
      onSubmitCapture={() => {
        brouillon.current = demandeBrouillon.current;
        demandeBrouillon.current = false;
      }}
      surEnvoi={(valeurs) =>
        enregistrer.mutateAsync({ ...valeurs, submit: !brouillon.current })
      }
    >
      <ChampTexte nom="description" libelle="Objet" maxLength={500} />
      <div className="flex flex-wrap items-start gap-4">
        <ChampMontant
          nom="amount_minor"
          libelle="Montant"
          devise={devise}
          className="w-45"
        />
        <ChampSegmente nom="currency" libelle="Devise" segments={DEVISES} />
      </div>
      {devise !== reference ? (
        applique ? (
          <p className="text-small text-texte-2">
            {montant
              ? `Soit ${formatMontant(convertir(montant, devise, applique), reference)}, `
              : ""}
            {phraseTaux(applique)}. L&apos;équivalent devient définitif à
            l&apos;approbation.
          </p>
        ) : taux.data ? (
          <Alerte
            ton="attention"
            titre="Aucun taux de change validé n'est en vigueur."
          >
            Une dépense en {devise} ne peut pas être enregistrée sans taux.
          </Alerte>
        ) : null
      ) : null}
      <ChampChoix
        nom="category_id"
        libelle="Catégorie"
        options={categories.map((c) => ({ valeur: c.id, libelle: c.name }))}
      />
      <ChampTexte
        nom="vendor"
        libelle="Bénéficiaire"
        facultatif
        maxLength={150}
        aide="Fournisseur ou personne payée."
      />
      <ChampDate
        nom="expense_date"
        libelle="Date de la dépense"
        max={aujourdhui()}
        className="w-45"
      />
      <ActionsFormulaire libelle="Soumettre à approbation" surAnnulation={surFin}>
        <Button
          variant="ghost"
          onClick={(evenement) => {
            demandeBrouillon.current = true;
            evenement.currentTarget.form?.requestSubmit();
          }}
        >
          Garder en brouillon
        </Button>
      </ActionsFormulaire>
    </Formulaire>
  );
}

function RefusDepense({
  depense,
  surFin,
}: {
  depense: Depense;
  surFin: () => void;
}) {
  const refuser = useEcriture<{ note: string }, Depense>({
    chemin: `/finance/expenses/${depense.id}/reject`,
    invalide: ["/finance"],
    succes: "Dépense refusée.",
    apresSucces: surFin,
  });
  return (
    <DialogueMotif
      ouvert
      surFermeture={surFin}
      titre="Refuser la dépense"
      description={`${depense.number}, ${formatMontant(depense.amount_minor, depense.currency)}. Son auteur pourra la corriger et la soumettre à nouveau.`}
      action="Refuser la dépense"
      actionEnCours="Refus…"
      destructif
      surEnvoi={(note) => refuser.mutateAsync({ note })}
    />
  );
}

function Paiement({
  depense,
  surFin,
}: {
  depense: Depense;
  surFin: () => void;
}) {
  const payer = useEcriture<SaisieVersement, Depense>({
    chemin: `/finance/expenses/${depense.id}/pay`,
    idempotente: true,
    invalide: ["/finance"],
    succes: "Dépense payée.",
    apresSucces: surFin,
  });
  return (
    <FormulaireVersement
      devise={depense.currency}
      libelle={`Payer ${formatMontant(depense.amount_minor, depense.currency)}`}
      surEnvoi={payer.mutateAsync}
      surAnnulation={surFin}
    />
  );
}

function ContrePassation({
  depense,
  surFin,
}: {
  depense: Depense;
  surFin: () => void;
}) {
  const especes = depense.method?.kind === "cash";
  const caisses = useLecture<{ items: Caisse[] }>(
    especes ? "/finance/cash-registers" : null,
    { parametres: { active: true }, fraicheur: 0 },
  );
  const ouvertes = (caisses.data?.items ?? []).filter(
    (c) => c.currency === depense.currency && c.open_session,
  );
  const [choisie, setChoisie] = React.useState<string | null>(null);
  const caisse = choisie ?? ouvertes[0]?.id ?? null;
  const { executer, dialogue } = useConfirmationIdentite("expense.reverse");
  const contrePasser = useEcriture<{ reason: string }, Depense>({
    chemin: `/finance/expenses/${depense.id}/reverse`,
    corps: (saisie) => ({ ...saisie, cash_register_id: especes ? caisse : null }),
    invalide: ["/finance"],
    succes: "Contre-écriture enregistrée.",
    apresSucces: surFin,
  });
  const idCaisse = React.useId();
  return (
    <>
      <DialogueMotif
        ouvert
        surFermeture={surFin}
        titre="Corriger par une contre-écriture"
        description={`${depense.number} ne comptera plus dans les dépenses, mais restera au journal. Cette action est définitive.`}
        action="Enregistrer la contre-écriture"
        destructif
        surEnvoi={(reason) =>
          executer(() => contrePasser.mutateAsync({ reason }))
        }
      >
        {especes && ouvertes.length > 0 ? (
          <div className="flex flex-col gap-1.5">
            <label htmlFor={idCaisse} className="text-small font-medium">
              Caisse qui reçoit les espèces rendues
            </label>
            <Select value={caisse ?? undefined} onValueChange={setChoisie}>
              <SelectTrigger id={idCaisse}>
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {ouvertes.map((c) => (
                  <SelectItem key={c.id} value={c.id}>
                    {c.name}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
        ) : null}
        {especes && caisses.data && ouvertes.length === 0 ? (
          <Alerte
            ton="attention"
            titre={`Ouvrez une caisse en ${depense.currency} pour recevoir les espèces rendues.`}
          />
        ) : null}
      </DialogueMotif>
      {dialogue}
    </>
  );
}
