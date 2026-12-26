"use client";

/**
 * Livre de paie d'un cycle : une ligne par employé, une colonne par rubrique,
 * nom et en-tête figés. La colonne du net garde la couleur du grand chiffre de
 * l'écran : c'est la même somme. Le détail d'un employé s'ouvre à côté.
 */

import * as React from "react";
import Link from "next/link";
import { ChevronRight, TriangleAlert } from "lucide-react";
import { ChampRechercheListe } from "@/components/patterns/liste";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import {
  GrandChiffre,
  decouperChiffre,
} from "@/components/patterns/grand-chiffre";
import { Initiales } from "@/components/patterns/initiales";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import {
  MontantPaie,
  estDeduction,
  texteMontant,
  texteQuantite,
  texteTaux,
} from "@/features/paie/affichage";
import { totauxOrdonnes } from "@/features/paie/resume-cycle";
import { EtatDuVersement } from "@/features/paie/versement-fiche";
import type {
  CycleDetail,
  EmployeRef,
  LignePaie,
  LigneRubrique,
  Montant,
  NatureLigne,
  TotalDevise,
} from "@/features/paie/types";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import { formatDecimal, type Currency } from "@/lib/format";
import { cn } from "@/lib/utils";

const PAR_PAGE = 100;

type ColonnePaie = {
  cle: string;
  titre: string;
  /** Total intermédiaire ou net : mis en valeur. */
  forte?: boolean;
  /** Ce qui est versé : la colonne que l'on cherche. */
  net?: boolean;
  deduction?: boolean;
  valeur: (ligne: LignePaie) => Montant | undefined;
  total: Montant;
};

function libelleDe({ kind, label }: Pick<LigneRubrique, "kind" | "label">) {
  // Les avances d'un même employé se lisent en une colonne.
  return kind === "advance" ? "Avances" : label;
}

function sommeDe(ligne: LignePaie, kind: NatureLigne, label: string) {
  const lignes = ligne.lines.filter(
    (rubrique) => rubrique.kind === kind && libelleDe(rubrique) === label,
  );
  if (lignes.length === 0) return undefined;
  if (lignes.some(({ amount_minor }) => amount_minor === null)) return null;
  return lignes.reduce((somme, { amount_minor }) => somme + (amount_minor ?? 0), 0);
}

/** Colonnes d'une devise : base, absences, gains, brut, retenues, avances, net. */
export function colonnesDuLivre(
  cycle: Pick<CycleDetail, "breakdown">,
  total: TotalDevise,
): ColonnePaie[] {
  const postes = cycle.breakdown.filter(
    (poste) => poste.currency === total.currency,
  );
  const colonnes = (natures: NatureLigne[]): ColonnePaie[] =>
    postes
      .filter(({ kind }) => natures.includes(kind))
      .map(({ kind, label, amount_minor }) => ({
        cle: `${kind}-${label}`,
        titre: label,
        deduction: estDeduction(kind),
        valeur: (ligne) => sommeDe(ligne, kind, label),
        total: amount_minor,
      }));
  const regle = total.already_settled_minor !== 0;
  return [
    ...colonnes(["base", "absence", "earning"]),
    {
      cle: "brut",
      titre: "Brut",
      forte: true,
      valeur: (ligne) => ligne.gross_minor,
      total: total.gross_minor,
    },
    ...colonnes(["deduction", "advance"]),
    ...(regle
      ? [
          {
            cle: "regle",
            titre: "Déjà réglé",
            deduction: true,
            valeur: (ligne: LignePaie) => ligne.already_settled_minor,
            total: total.already_settled_minor,
          },
        ]
      : []),
    {
      cle: "net",
      titre: "Net à payer",
      forte: true,
      net: true,
      valeur: (ligne) => ligne.net_minor,
      total: total.net_minor,
    },
    ...colonnes(["employer_contribution"]).map((colonne) => ({
      ...colonne,
      titre: `${colonne.titre} (employeur)`,
    })),
  ];
}

/** Nombre seul : la devise est dans le titre du tableau. */
function Cellule({
  colonne,
  valeur,
  devise,
}: {
  colonne: ColonnePaie;
  valeur: Montant | undefined;
  devise: Currency;
}) {
  if (valeur === undefined) return null;
  if (valeur === null) return <MontantPaie valeur={null} devise={devise} />;
  if (valeur === 0) return "0";
  return decouperChiffre(
    texteMontant(colonne.deduction ? -valeur : valeur, devise),
  )[0];
}

/** Le salaire qui manque se voit dans la liste, pas seulement dans le détail. */
function ResteDu({ ligne }: { ligne: LignePaie }) {
  return ligne.payslip?.payment_status === "pending" ? (
    <Statut ton="warning" icone={TriangleAlert}>
      À verser de nouveau
    </Statut>
  ) : null;
}

const DEVISES: Record<Currency, string> = {
  USD: "En dollars américains",
  CDF: "En francs congolais",
};

/** Teinte d'une cellule : le net ressort, le brut se lit, le reste s'efface. */
const teinte = ({ net, forte }: ColonnePaie) =>
  net
    ? // Le net reste en vue quand les rubriques débordent.
      "sticky right-0 z-10 bg-rose font-semibold text-encre-rose"
    : forte
      ? "bg-fond font-semibold"
      : "bg-fond text-texte-2";

function LivreDevise({
  cycle,
  total,
  lignes,
  surOuverture,
}: {
  cycle: CycleDetail;
  total: TotalDevise;
  lignes: LignePaie[];
  surOuverture: (ligne: LignePaie) => void;
}) {
  const colonnes = colonnesDuLivre(cycle, total);
  const legende = `Paies en ${total.currency}, ${cycle.period_label}`;
  return (
    <div className="flex flex-col gap-3">
      <h3 className="text-headline font-semibold">
        {DEVISES[total.currency]}{" "}
        <span className="font-normal text-texte-3">
          {total.employee_count} employé{total.employee_count > 1 ? "s" : ""}
        </span>
      </h3>
      <div
        className={cn(
          "hidden overflow-auto md:block",
          // Au-delà, l'en-tête et le total restent en vue pendant le défilement.
          lignes.length > 15 && "max-h-[70dvh]",
        )}
        role="region"
        aria-label={legende}
        // Une zone qui défile doit être atteignable au clavier.
        tabIndex={0}
      >
        <table className="w-full border-separate border-spacing-0 text-small">
          <caption className="sr-only">{legende}</caption>
          <thead>
            <tr>
              <th
                scope="col"
                className="sticky top-0 left-0 z-20 h-11 min-w-72 border-b border-separateur bg-fond pr-4 text-left text-micro font-semibold text-texte-2"
              >
                Employé
              </th>
              {colonnes.map((colonne) => (
                <th
                  key={colonne.cle}
                  scope="col"
                  className={cn(
                    "sticky top-0 z-10 h-11 min-w-26 px-2.5 text-right text-micro font-semibold",
                    colonne.net
                      ? "right-0 z-20 rounded-t-lg bg-rose text-encre-rose"
                      : "border-b border-separateur bg-fond text-texte-2",
                  )}
                >
                  {colonne.titre}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {lignes.map((ligne) => (
              // Le clic du nom remonte à la ligne : clavier et souris, un geste.
              <tr
                key={ligne.id}
                onClick={() => surOuverture(ligne)}
                className="group cursor-pointer"
              >
                <th
                  scope="row"
                  className="sticky left-0 z-10 h-14 border-b border-separateur bg-fond py-2 pr-4 text-left font-normal group-hover:bg-survol"
                >
                  <span className="flex items-center gap-3">
                    <Initiales nom={ligne.employee.display_name} />
                    <span className="flex min-w-0 flex-col">
                      <button
                        type="button"
                        className="text-left font-semibold text-texte-1"
                      >
                        {ligne.employee.display_name}
                      </button>
                      <span className="text-caption text-texte-3">
                        {ligne.employee.function_title ??
                          ligne.employee.employee_number}
                      </span>
                      <ResteDu ligne={ligne} />
                    </span>
                  </span>
                </th>
                {colonnes.map((colonne) => (
                  <td
                    key={colonne.cle}
                    className={cn(
                      "h-14 px-2.5 text-right whitespace-nowrap tabular",
                      teinte(colonne),
                      !colonne.net &&
                        "border-b border-separateur group-hover:bg-survol",
                    )}
                  >
                    <Cellule
                      colonne={colonne}
                      valeur={colonne.valeur(ligne)}
                      devise={total.currency}
                    />
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
          <tfoot>
            <tr>
              <th
                scope="row"
                className="sticky bottom-0 left-0 z-20 bg-fond text-left font-semibold"
              >
                <span className="flex h-13 items-center rounded-l-lg bg-structure px-4">
                  Total général
                </span>
              </th>
              {colonnes.map((colonne) => (
                <td
                  key={colonne.cle}
                  className={cn(
                    "group/total sticky bottom-0 z-10 bg-fond font-semibold whitespace-nowrap tabular",
                    colonne.net && "right-0 z-20",
                  )}
                >
                  <span
                    className={cn(
                      "flex h-13 items-center justify-end px-2.5",
                      colonne.net
                        ? "rounded-b-lg bg-rose text-encre-rose"
                        : "bg-structure group-last/total:rounded-r-lg",
                    )}
                  >
                    <Cellule
                      colonne={colonne}
                      valeur={colonne.total}
                      devise={total.currency}
                    />
                  </span>
                </td>
              ))}
            </tr>
          </tfoot>
        </table>
      </div>

      <ul aria-label={legende} className="flex flex-col md:hidden">
        {lignes.map((ligne) => (
          <li
            key={ligne.id}
            className="border-b border-separateur last:border-b-0"
          >
            <button
              type="button"
              onClick={() => surOuverture(ligne)}
              className="flex min-h-16 w-full items-center gap-3 py-3 text-left"
            >
              <Initiales nom={ligne.employee.display_name} />
              <span className="flex min-w-0 flex-1 flex-col">
                <span className="text-headline font-semibold">
                  {ligne.employee.display_name}
                </span>
                <span className="text-small text-texte-2">
                  Brut{" "}
                  <MontantPaie
                    valeur={ligne.gross_minor}
                    devise={ligne.currency}
                  />
                </span>
                <ResteDu ligne={ligne} />
              </span>
              <span className="text-small font-semibold">
                <MontantPaie valeur={ligne.net_minor} devise={ligne.currency} />
              </span>
              <ChevronRight
                aria-hidden="true"
                className="size-4 shrink-0 text-texte-3"
              />
            </button>
          </li>
        ))}
        {/* Le pied du grand tableau : ces totaux ne se lisent nulle part ailleurs. */}
        <li className="flex flex-col gap-1 rounded-lg bg-structure px-3 py-3 text-small">
          <span className="font-semibold">Total général</span>
          <dl className="flex flex-col gap-0.5">
            {colonnes.map((colonne) => (
              <div key={colonne.cle} className="flex justify-between gap-3">
                <dt className="text-texte-2">{colonne.titre}</dt>
                <dd className={cn("tabular", colonne.forte && "font-semibold")}>
                  <Cellule
                    colonne={colonne}
                    valeur={colonne.total}
                    devise={total.currency}
                  />
                </dd>
              </div>
            ))}
          </dl>
        </li>
      </ul>
    </div>
  );
}

/** Lignes d'une paie avec assiette, taux et justification. */
export function DetailRubriques({
  lignes,
  devise,
}: {
  lignes: readonly LigneRubrique[];
  devise: Currency;
}) {
  return (
    <ul className="flex flex-col">
      {lignes.map((ligne, rang) => (
        <li
          key={rang}
          className="flex items-start justify-between gap-4 border-b border-separateur py-3 last:border-b-0"
        >
          <div className="flex min-w-0 flex-col gap-0.5">
            <span className="text-small font-semibold">{ligne.label}</span>
            {ligne.percentage ? (
              <span className="text-caption text-texte-2">
                {texteTaux(ligne.percentage)}
                {ligne.base_amount_minor !== null ? (
                  <>
                    {" de "}
                    <MontantPaie
                      valeur={ligne.base_amount_minor}
                      devise={devise}
                    />
                  </>
                ) : null}
              </span>
            ) : null}
            {ligne.quantity ? (
              <span className="text-caption text-texte-2">
                {ligne.kind === "absence" ? (
                  texteQuantite(ligne.quantity, "jour")
                ) : (
                  <>
                    {formatDecimal(ligne.quantity)} ×{" "}
                    <MontantPaie
                      valeur={ligne.base_amount_minor}
                      devise={devise}
                    />
                  </>
                )}
              </span>
            ) : null}
            {ligne.kind === "employer_contribution" ? (
              <span className="text-caption text-texte-2">
                Pour information, non déduit du net
              </span>
            ) : null}
            {ligne.note ? (
              <span className="text-caption text-texte-2">{ligne.note}</span>
            ) : null}
          </div>
          <span className="shrink-0 text-small">
            <MontantPaie
              valeur={ligne.amount_minor}
              devise={devise}
              deduction={estDeduction(ligne.kind)}
            />
          </span>
        </li>
      ))}
    </ul>
  );
}

/** Du brut au net : ce qui s'ajoute, puis ce qui vient en moins. */
export function TotauxPaie({
  totaux,
  devise,
}: {
  totaux: Pick<
    LignePaie,
    | "gross_minor"
    | "deductions_minor"
    | "advances_minor"
    | "already_settled_minor"
  >;
  devise: Currency;
}) {
  const lignes: [string, Montant, boolean][] = [
    ["Brut", totaux.gross_minor, false],
    [
      "Retenues et avances",
      somme(totaux.deductions_minor, totaux.advances_minor),
      true,
    ],
  ];
  if (totaux.already_settled_minor !== 0) {
    lignes.push(["Déjà réglé pour ce mois", totaux.already_settled_minor, true]);
  }
  return lignes.map(([libelle, valeur, deduction]) => (
    <div key={libelle} className="flex justify-between gap-4">
      <dt>{libelle}</dt>
      <dd>
        <MontantPaie
          valeur={valeur}
          devise={devise}
          deduction={deduction && valeur !== 0}
        />
      </dd>
    </div>
  ));
}

function DetailPaie({
  cycle,
  ligne,
  surExclusion,
  surFermeture,
}: {
  cycle: CycleDetail;
  ligne: LignePaie;
  surExclusion?: (employe: EmployeRef) => void;
  surFermeture: () => void;
}) {
  const { currency: devise } = ligne;
  // Sans contrat, il n'y a pas de jours à compter.
  const partiel =
    ligne.contract_id !== null &&
    ligne.days_covered !== null &&
    ligne.days_in_period !== null &&
    ligne.days_covered < ligne.days_in_period;
  return (
    <div className="flex flex-col gap-5">
      {partiel ? (
        <p className="text-small text-texte-2">
          {ligne.days_covered} jours sous contrat sur {ligne.days_in_period}.
        </p>
      ) : null}
      <DetailRubriques lignes={ligne.lines} devise={devise} />
      <dl className="flex flex-col gap-2 rounded-xl bg-rose p-5 text-small text-encre-rose">
        <TotauxPaie totaux={ligne} devise={devise} />
        <div className="mt-1 flex flex-col border-t border-current/15 pt-3">
          <dt className="font-semibold">Net à payer</dt>
          <dd>
            <GrandChiffre>{texteMontant(ligne.net_minor, devise)}</GrandChiffre>
          </dd>
        </div>
        {ligne.overpaid_minor ? (
          <div className="flex justify-between gap-4">
            <dt>Trop-perçu, à retenir ensuite</dt>
            <dd>
              <MontantPaie valeur={ligne.overpaid_minor} devise={devise} />
            </dd>
          </div>
        ) : null}
      </dl>
      <EtatDuVersement
        cycle={cycle}
        ligne={ligne}
        surFermeture={surFermeture}
      />
      {ligne.payslip ? (
        <Button asChild variant="secondary" className="self-start">
          <Link href={`/personnel/paie/fiches/${ligne.payslip.id}`}>
            Ouvrir la fiche {ligne.payslip.number}
          </Link>
        </Button>
      ) : null}
      {surExclusion ? (
        <Button
          variant="secondary"
          className="self-start"
          onClick={() => {
            surFermeture();
            surExclusion(ligne.employee);
          }}
        >
          Écarter de ce cycle…
        </Button>
      ) : null}
    </div>
  );
}

function somme(...montants: Montant[]): Montant {
  return montants.includes(null)
    ? null
    : montants.reduce<number>((total, montant) => total + (montant ?? 0), 0);
}

export function LivreDePaie({
  cycle,
  surExclusion,
}: {
  cycle: CycleDetail;
  /** Absent : le cycle n'est plus modifiable par cet utilisateur. */
  surExclusion?: (employe: EmployeRef) => void;
}) {
  const [recherche, setRecherche] = React.useState("");
  const [page, setPage] = React.useState(1);
  const [ouverte, setOuverte] = React.useState<LignePaie | null>(null);
  const lecture = useLecture<PageApi<LignePaie>>(
    `/payroll/runs/${cycle.id}/items`,
    {
      parametres: { q: recherche, page, page_size: PAR_PAGE },
      garderPrecedent: true,
    },
  );
  const chercher = React.useCallback((q: string) => {
    setRecherche(q);
    setPage(1);
  }, []);
  const pages = Math.ceil((lecture.data?.total ?? 0) / PAR_PAGE);
  // Un recalcul peut vider la page lue : ce n'est pas un cycle sans paie.
  if (
    page > 1 &&
    lecture.data?.items.length === 0 &&
    !lecture.isPlaceholderData
  ) {
    setPage(1);
  }

  return (
    <SectionPage
      titre="Paies par employé"
      actions={
        <ChampRechercheListe
          valeur={recherche}
          surChangement={chercher}
          invite="Rechercher un employé"
          className="max-md:w-72"
        />
      }
    >
      <EtatLecture
        lecture={lecture}
        titreErreur="Les paies n'ont pas pu être chargées."
        chargement={<SkeletonTable rows={8} columns={6} />}
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            title={
              recherche
                ? "Aucun employé ne correspond."
                : "Aucune paie dans ce cycle."
            }
          />
        }
      >
        {({ items }) => (
          <div className="flex flex-col gap-8">
            {totauxOrdonnes(cycle).map((total) => {
              const lignes = items.filter(
                (ligne) => ligne.currency === total.currency,
              );
              return lignes.length > 0 ? (
                <LivreDevise
                  key={total.currency}
                  cycle={cycle}
                  total={total}
                  lignes={lignes}
                  surOuverture={setOuverte}
                />
              ) : null;
            })}
          </div>
        )}
      </EtatLecture>
      {pages > 1 ? (
        <nav
          aria-label="Pagination des paies"
          className="flex items-center justify-end gap-3"
        >
          <span className="text-small text-texte-2 tabular">
            Page {page} sur {pages}
          </span>
          <Button
            variant="secondary"
            disabled={page <= 1}
            onClick={() => setPage(page - 1)}
          >
            Précédent
          </Button>
          <Button
            variant="secondary"
            disabled={page >= pages}
            onClick={() => setPage(page + 1)}
          >
            Suivant
          </Button>
        </nav>
      ) : null}
      <Sheet
        open={ouverte !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) setOuverte(null);
        }}
      >
        <SheetContent
          titre={ouverte?.employee.display_name ?? ""}
          description={
            ouverte
              ? `${ouverte.employee.employee_number} · ${ouverte.employee.function_title ?? ""} · ${cycle.period_label}`
              : undefined
          }
        >
          {ouverte ? (
            <DetailPaie
              cycle={cycle}
              ligne={ouverte}
              surExclusion={surExclusion}
              surFermeture={() => setOuverte(null)}
            />
          ) : null}
        </SheetContent>
      </Sheet>
    </SectionPage>
  );
}
