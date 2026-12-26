"use client";

/** Factures, paiements et reçus (UX-PAR-05, US-21-08), en lecture seule. */

import {
  ChevronDown,
  CircleAlert,
  CircleCheck,
  ReceiptText,
  Undo2,
  Wallet,
} from "lucide-react";
import { AlerteErreur } from "@/components/patterns/alerte";
import { APLATS } from "@/components/patterns/aplats";
import { Avancement } from "@/components/patterns/avancement";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { StatusBadge, Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { BoutonFichier } from "@/features/famille/bouton-fichier";
import { Ligne, SqueletteAplats, Valeur } from "@/features/famille/ligne";
import { FRAICHEUR, formatDateSimple, nomFichier } from "@/features/famille/textes";
import type {
  Facture,
  FinancesEnfant,
  Paiement,
  Remboursement,
} from "@/features/famille/types";
import {
  NATURES_REMISE,
  soldeeParAvoir,
  valeurRemise,
} from "@/features/finance/affichage";
import type { Remise } from "@/features/finance/types";
import { telecharger } from "@/lib/api/client";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import { formatLongDate, formatMontant, type Currency } from "@/lib/format";
import { usePermissions, useSession } from "@/lib/session";
import { cn } from "@/lib/utils";

/** Prochaine somme attendue dans une devise, hors retard, et sa date limite. */
export function prochaineEcheance(
  factures: readonly Facture[],
  devise: Currency,
): { date: string; montant: number } | null {
  const attendues = factures
    .filter(
      (facture) =>
        facture.currency === devise &&
        facture.status !== "void" &&
        facture.balance_minor > 0,
    )
    .flatMap((facture) =>
      facture.installments.length > 0
        ? facture.installments
            .filter((echeance) => !echeance.overdue)
            .map((echeance) => ({
              date: echeance.due_date,
              montant: echeance.amount_minor - echeance.paid_minor,
            }))
        : facture.overdue
          ? []
          : [{ date: facture.due_date, montant: facture.balance_minor }],
    )
    .filter(({ montant }) => montant > 0);
  const date = attendues.map((echeance) => echeance.date).sort()[0];
  if (!date) return null;
  return {
    date,
    montant: attendues
      .filter((echeance) => echeance.date === date)
      .reduce((somme, echeance) => somme + echeance.montant, 0),
  };
}

function Soldes({
  totaux,
  factures,
}: {
  totaux: FinancesEnfant["currency_totals"];
  factures: readonly Facture[];
}) {
  // La devise encore due d'abord : c'est elle que la famille vient chercher.
  const ordonnes = [...totaux].sort(
    (a, b) => Number(b.balance_minor > 0) - Number(a.balance_minor > 0),
  );
  const dus = totaux.filter((total) => total.balance_minor > 0).length;
  const avoirs = (total: FinancesEnfant["currency_totals"][number]) =>
    total.credited_minor
      ? `Avoirs déduits : ${formatMontant(total.credited_minor, total.currency)}`
      : null;
  return (
    <dl
      className={cn(
        "grid gap-3",
        totaux.length > 1 && dus !== 1 && "md:grid-cols-2",
      )}
    >
      {ordonnes.map((total) => {
        const ensuite = prochaineEcheance(factures, total.currency);
        // Une devise soldée s'efface devant celle qui reste due.
        if (dus > 0 && total.balance_minor <= 0) {
          return (
            <div
              key={total.currency}
              className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-0.5 rounded-lg bg-structure px-5 py-4 tabular md:px-7"
            >
              <dt className="text-headline font-semibold">
                Reste à payer en {total.currency === "USD" ? "dollars" : "francs"}
              </dt>
              <dd className="text-headline font-semibold">
                {formatMontant(total.balance_minor, total.currency)}
              </dd>
              <dd className="basis-full text-small text-texte-2">
                {formatMontant(total.paid_minor, total.currency)} payés sur{" "}
                {formatMontant(total.invoiced_minor, total.currency)}
              </dd>
              {avoirs(total) ? (
                <dd className="basis-full text-small text-texte-2">
                  {avoirs(total)}
                </dd>
              ) : null}
              {total.credit_minor > 0 ? (
                <dd className="basis-full text-small text-texte-2">
                  Avance disponible :{" "}
                  {formatMontant(total.credit_minor, total.currency)}
                </dd>
              ) : null}
            </div>
          );
        }
        return (
          <div
            key={total.currency}
            className={cn("flex flex-col rounded-xl p-5 md:p-7", APLATS.beurre)}
          >
            <dt className="text-headline font-semibold">
              Reste à payer en {total.currency === "USD" ? "dollars" : "francs"}
            </dt>
            {/* La taille suit la largeur de l'aplat : des millions de francs tiennent. */}
            <dd className="@container pt-1">
              <Valeur className="text-solde">
                {formatMontant(total.balance_minor, total.currency)}
              </Valeur>
            </dd>
            {total.overdue_minor > 0 ? (
              <dd className="pt-2">
                <StatusBadge
                  tone="danger"
                  icon={CircleAlert}
                  className="h-auto min-h-8 rounded-full px-3 text-small whitespace-normal"
                >
                  dont {formatMontant(total.overdue_minor, total.currency)} en
                  retard
                </StatusBadge>
              </dd>
            ) : null}
            {ensuite ? (
              <dd className="pt-3 text-headline font-semibold text-balance tabular">
                {formatMontant(ensuite.montant, total.currency)} à payer avant le{" "}
                {formatDateSimple(ensuite.date)}
              </dd>
            ) : null}
            <dd className="flex flex-col gap-2 pt-4 text-small tabular">
              {/* La part hachurée est le reste : les avoirs n'y comptent plus. */}
              {total.invoiced_minor > (total.credited_minor ?? 0) ? (
                <Avancement
                  fait={total.paid_minor}
                  total={total.invoiced_minor - (total.credited_minor ?? 0)}
                  libelle={`${formatMontant(total.paid_minor, total.currency)} payés sur ${formatMontant(total.invoiced_minor, total.currency)}`}
                />
              ) : null}
              <span>
                {formatMontant(total.paid_minor, total.currency)} payés sur{" "}
                {formatMontant(total.invoiced_minor, total.currency)}
              </span>
              {avoirs(total) ? <span>{avoirs(total)}</span> : null}
            </dd>
            {total.credit_minor > 0 ? (
              <dd className="pt-1 text-small tabular">
                Avance disponible :{" "}
                {formatMontant(total.credit_minor, total.currency)}
              </dd>
            ) : null}
          </div>
        );
      })}
    </dl>
  );
}

function EtatFacture({ facture }: { facture: Facture }) {
  if (facture.status === "void") return <>Annulée</>;
  if (facture.overdue) {
    return (
      <Statut ton="danger" icone={CircleAlert}>
        En retard
      </Statut>
    );
  }
  if (facture.status === "paid") {
    return (
      <Statut ton="success" icone={CircleCheck}>
        {soldeeParAvoir(facture) ? "Soldée par avoir" : "Payée"}
      </Statut>
    );
  }
  return (
    <>
      À payer avant le{" "}
      {formatDateSimple(facture.next_due_date ?? facture.due_date)}
    </>
  );
}

function LigneEcheance({
  echeance,
  devise,
  avecAvoir,
}: {
  echeance: Facture["installments"][number];
  devise: Facture["currency"];
  /** Un avoir couvre les échéances comme un paiement, sans que rien soit payé. */
  avecAvoir: boolean;
}) {
  const reste = Math.max(echeance.amount_minor - echeance.paid_minor, 0);
  return (
    <li className="flex items-baseline justify-between gap-4 border-b border-separateur py-2.5 text-small last:border-b-0">
      <span className="flex min-w-0 flex-col">
        <span className="font-semibold text-texte-1">{echeance.label}</span>
        <span className={echeance.overdue ? "text-danger" : "text-texte-2"}>
          {reste === 0
            ? avecAvoir
              ? "Soldée"
              : "Payée"
            : `${echeance.overdue ? "En retard depuis le" : "Avant le"} ${formatDateSimple(echeance.due_date)}`}
        </span>
      </span>
      <span className="flex shrink-0 flex-col text-right font-semibold text-texte-1 tabular">
        {formatMontant(reste || echeance.amount_minor, devise)}
        {reste > 0 && echeance.paid_minor > 0 ? (
          <span className="font-normal text-texte-2">
            sur {formatMontant(echeance.amount_minor, devise)}
          </span>
        ) : null}
      </span>
    </li>
  );
}

/** Ce que l'école a corrigé, et pourquoi ; sans le détail, le total seul. */
function AvoirsFacture({ facture }: { facture: Facture }) {
  const montant = (mineur: number) => formatMontant(mineur, facture.currency);
  const { credit_notes: avoirs = [], credited_minor: total = 0 } = facture;
  if (avoirs.length === 0 && total <= 0) return null;
  return (
    <div className="mt-1 flex flex-col gap-1 text-small text-texte-2 tabular">
      {avoirs.length === 0 ? <p>Avoir déduit : {montant(total)}</p> : null}
      {avoirs.map((avoir) => (
        <p key={avoir.id}>
          Avoir déduit : {montant(avoir.amount_minor)} ({avoir.reason})
          {avoir.released_minor > 0
            ? `, dont ${montant(avoir.released_minor)} ajoutés à l'avance`
            : ""}
        </p>
      ))}
    </div>
  );
}

/** Ce qui est facturé : la première question d'un parent devant un montant. */
function FraisFacture({ facture }: { facture: Facture }) {
  const { lines: lignes = [], currency } = facture;
  if (lignes.length === 0) return null;
  return (
    <ul
      aria-label={`Frais de la facture ${facture.number}`}
      className="mt-2 flex flex-col gap-1 text-small text-texte-2 tabular"
    >
      {lignes.map((ligne) => (
        <li key={ligne.id} className="flex justify-between gap-4">
          <span className="min-w-0 wrap-anywhere">{ligne.description}</span>
          <span className="shrink-0 text-right">
            {formatMontant(ligne.total_minor, currency)}{" "}
            {ligne.discount_minor > 0 ? (
              // Sur sa ligne : à 360 px, deux montants ne laissaient rien au libellé.
              <span className="block text-caption">
                au lieu de{" "}
                {formatMontant(
                  ligne.unit_amount_minor * ligne.quantity,
                  currency,
                )}
              </span>
            ) : null}
          </span>
        </li>
      ))}
    </ul>
  );
}

function LigneFacture({ facture }: { facture: Facture }) {
  const { currency, installments, payment_plan: accorde } = facture;
  const ouverte = facture.balance_minor > 0 && facture.status !== "void";
  const nombre = `${installments.length} échéance${installments.length > 1 ? "s" : ""}`;
  return (
    <Ligne
      titre={facture.number}
      detail={<EtatFacture facture={facture} />}
      valeur={
        <span className="flex flex-col">
          <span className={facture.status === "void" ? "text-texte-3 line-through" : undefined}>
            {formatMontant(ouverte ? facture.balance_minor : facture.total_minor, currency)}
          </span>
          {ouverte && facture.balance_minor < facture.total_minor ? (
            <span className="text-small font-normal text-texte-2">
              sur {formatMontant(facture.total_minor, currency)}
            </span>
          ) : null}
        </span>
      }
    >
      <FraisFacture facture={facture} />
      {facture.discount_minor > 0 ? (
        <p className="mt-1 text-small text-texte-2 tabular">
          Remise déjà comprise : {formatMontant(facture.discount_minor, currency)}
        </p>
      ) : null}
      <AvoirsFacture facture={facture} />
      {ouverte && (accorde || installments.length > 1) ? (
        // Des dates convenues avec l'école se lisent sans avoir à les chercher.
        <details open={Boolean(accorde)} className="group/echeances mt-3">
          <summary className="inline-flex min-h-11 cursor-pointer list-none items-center gap-2 rounded-full bg-survol pr-3.5 pl-4.5 text-small font-semibold text-texte-1 transition-colors hover:bg-selection [&::-webkit-details-marker]:hidden">
            {accorde ? `Échéancier accordé : ${nombre}` : `Voir les ${nombre}`}
            <ChevronDown
              aria-hidden="true"
              className="size-4.5 transition-transform duration-200 ease-out group-open/echeances:rotate-180"
            />
          </summary>
          {accorde ? (
            <p className="mt-3 text-small wrap-anywhere text-texte-2">
              L&apos;école a accordé ces dates le{" "}
              {formatLongDate(accorde.granted_at)}. Motif : {accorde.reason}
            </p>
          ) : null}
          <ul className="mt-3 rounded-lg bg-structure px-4 py-1.5">
            {installments.map((echeance) => (
              <LigneEcheance
                key={echeance.sequence}
                echeance={echeance}
                devise={currency}
                // Un avoir baisse un échéancier au lieu d'en couvrir les dates.
                avecAvoir={!accorde && (facture.credited_minor ?? 0) > 0}
              />
            ))}
          </ul>
        </details>
      ) : null}
      <div className="mt-3">
        <BoutonFichier
          libelle="Facture (PDF)"
          description={`Ouvrir la facture ${facture.number} en PDF`}
          ouvrir={() =>
            telecharger(
              `/finance/invoices/${facture.id}/pdf`,
              `${nomFichier("facture", facture.number)}.pdf`,
            )
          }
        />
      </div>
    </Ligne>
  );
}

/** Ce que l'école a répondu à une demande de remise, et pourquoi. */
function LigneRemise({ remise }: { remise: Remise }) {
  const accordee = remise.status === "approved";
  // Une remise ne vaut que pour son année : plus rien à en attendre ensuite.
  const enCours = useSession().current_year?.id === remise.year.id;
  const deduit = remise.applied
    .map(({ amount_minor, currency }) => formatMontant(amount_minor, currency))
    .join(" et ");
  return (
    <Ligne
      titre={remise.fee?.name ?? "Tous les frais de l'année"}
      detail={
        <>
          {remise.nature ? `${NATURES_REMISE[remise.nature]} · ` : ""}
          {accordee ? "Accordée" : "Refusée"}
          {remise.decided_at ? ` le ${formatLongDate(remise.decided_at)}` : ""} ·{" "}
          {remise.year.name}
        </>
      }
      valeur={
        <span className={accordee ? undefined : "font-normal text-texte-2"}>
          {valeurRemise(remise)}
        </span>
      }
    >
      <div className="mt-1 flex flex-col gap-1 text-small wrap-anywhere text-texte-2 tabular">
        <p>Motif de la demande : {remise.reason}</p>
        {remise.decision_note ? (
          <p>Réponse de l&apos;école : {remise.decision_note}</p>
        ) : null}
        {accordee && deduit ? (
          <p>Déjà déduits de vos factures : {deduit}</p>
        ) : accordee && enCours ? (
          <p>Elle sera déduite de la prochaine facture.</p>
        ) : null}
        {accordee ? null : (
          <p>Pour en parler, adressez-vous à l&apos;école.</p>
        )}
      </div>
    </Ligne>
  );
}

/** Absente tant que l'école n'a rien décidé. */
function Remises({ eleveId }: { eleveId: string }) {
  const { peut } = usePermissions();
  const { data, error, refetch } = useLecture<PageApi<Remise>>(
    peut("invoice.read") ? "/finance/discounts" : null,
    {
      parametres: { student_id: eleveId, page_size: 100 },
      fraicheur: FRAICHEUR,
    },
  );
  if (error && !data) {
    return (
      <AlerteErreur
        titre="Les remises n'ont pas pu être chargées."
        action={
          <Button variant="secondary" size="sm" onClick={() => void refetch()}>
            Réessayer
          </Button>
        }
      />
    );
  }
  // Un parent qui travaille à l'école lit aussi les demandes : pas ici.
  const decidees = data?.items.filter(({ status }) => status !== "pending") ?? [];
  if (decidees.length === 0) return null;
  return (
    <SectionPage titre="Remises" className="gap-1">
      <ul>
        {decidees.map((remise) => (
          <LigneRemise key={remise.id} remise={remise} />
        ))}
      </ul>
    </SectionPage>
  );
}

function LignePaiement({ paiement }: { paiement: Paiement }) {
  const { receipt_id: recu, receipt_number: numero } = paiement;
  return (
    <Ligne
      icone={ReceiptText}
      titre={formatLongDate(paiement.paid_at)}
      detail={[paiement.method.name, numero ?? paiement.number].join(" · ")}
      valeur={formatMontant(paiement.amount_minor, paiement.currency)}
    >
      {recu ? (
        <div className="mt-3 pl-14.5">
          <BoutonFichier
            libelle="Reçu (PDF)"
            description={`Ouvrir le reçu ${numero ?? ""} en PDF`}
            ouvrir={() =>
              telecharger(
                `/finance/receipts/${recu}/pdf`,
                `${nomFichier("recu", numero ?? paiement.number)}.pdf`,
              )
            }
          />
        </div>
      ) : null}
    </Ligne>
  );
}

/** Argent rendu par l'école, avec son reçu. */
function LigneRemboursement({ remboursement: r }: { remboursement: Remboursement }) {
  return (
    <Ligne
      icone={Undo2}
      titre={r.paid_at ? formatLongDate(r.paid_at) : r.number}
      detail={`Rendu par l'école · ${r.reason}`}
      valeur={formatMontant(r.amount_minor, r.currency)}
    >
      <div className="mt-3 pl-14.5">
        <BoutonFichier
          libelle="Reçu (PDF)"
          description={`Ouvrir le reçu du remboursement ${r.number} en PDF`}
          ouvrir={() =>
            telecharger(
              `/finance/refunds/${r.id}/pdf`,
              `${nomFichier("recu", r.number)}.pdf`,
            )
          }
        />
      </div>
    </Ligne>
  );
}

export function PaiementsDeLEnfant({ eleveId }: { eleveId: string }) {
  const finances = useLecture<FinancesEnfant>(
    `/family/children/${eleveId}/finance`,
    { fraicheur: FRAICHEUR },
  );
  const remises = <Remises eleveId={eleveId} />;
  return (
    <EtatLecture
      lecture={finances}
      titreErreur="La situation financière n'a pas pu être chargée."
      chargement={
        <SqueletteAplats
          nombre={1}
          className="h-56"
          libelle="Chargement de la situation financière…"
        />
      }
      estVide={({ invoices, payments }) =>
        invoices.length === 0 && payments.length === 0
      }
      vide={
        // Une remise peut être décidée avant la première facture.
        <div className="flex max-w-texte flex-col gap-7">
          <EmptyState
            icon={Wallet}
            title="Aucune facture n'a encore été émise."
            description="Les factures, les paiements et les reçus apparaîtront ici."
          />
          {remises}
        </div>
      }
    >
      {({ currency_totals, invoices, payments, refunds = [] }) => (
        <div className="flex max-w-texte flex-col gap-7">
          <div className="flex flex-col gap-3">
            <Soldes totaux={currency_totals} factures={invoices} />
            <p className="text-small text-texte-2">
              Les paiements se font auprès de l&apos;école, contre un reçu.
            </p>
          </div>
          <SectionPage titre="Factures" className="gap-1">
            {invoices.length > 0 ? (
              <ul>
                {invoices.map((facture) => (
                  <LigneFacture key={facture.id} facture={facture} />
                ))}
              </ul>
            ) : (
              <p className="text-body text-texte-2">Aucune facture.</p>
            )}
          </SectionPage>
          {remises}
          <SectionPage titre="Paiements et reçus" className="gap-1">
            {payments.length > 0 ? (
              <ul>
                {payments.map((paiement) => (
                  <LignePaiement key={paiement.id} paiement={paiement} />
                ))}
              </ul>
            ) : (
              <p className="text-body text-texte-2">
                Aucun paiement enregistré.
              </p>
            )}
          </SectionPage>
          {refunds.length > 0 ? (
            <SectionPage titre="Remboursements" className="gap-1">
              <ul>
                {refunds.map((remboursement) => (
                  <LigneRemboursement
                    key={remboursement.id}
                    remboursement={remboursement}
                  />
                ))}
              </ul>
            </SectionPage>
          ) : null}
        </div>
      )}
    </EtatLecture>
  );
}
