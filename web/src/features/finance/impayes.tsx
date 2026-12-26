"use client";

/**
 * Impayés élève par élève (UX-FIN-10) : par niveau, classe et période
 * d'échéance ; export du tableau et rappel aux familles.
 */

import * as React from "react";
import { BellRing, ChevronDown, FileText, Sheet as Tableur } from "lucide-react";
import { toast } from "sonner";
import { Alerte } from "@/components/patterns/alerte";
import { BarreActions } from "@/components/patterns/barre-actions";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { Initiales } from "@/components/patterns/initiales";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { telecharger, type ParametresApi } from "@/lib/api/client";
import { useEcriture } from "@/lib/api/requetes";
import { formatDate, formatMontant } from "@/lib/format";
import { usePermissions } from "@/lib/session";
import {
  MontantsParDevise,
  NIVEAUX,
  pluriel,
} from "@/features/finance/affichage";
import { ChampsPeriode } from "@/features/finance/periode";
import {
  CaseLigne,
  ChoisirLaPage,
  useSelection,
} from "@/features/finance/selection";
import type {
  PageSoldes,
  ResultatRelance,
  SoldeEleve,
} from "@/features/finance/types";

const FILTRES = ["level", "class_id", "overdue", "from", "to"] as const;

export const EN_RETARD = {
  cle: "overdue",
  libelle: "Échéances",
  options: [{ valeur: "true", libelle: "en retard" }],
};

const enRetard = (solde: SoldeEleve) =>
  solde.currency_totals.some((total) => total.overdue_minor > 0);

function Exporter({ parametres }: { parametres: ParametresApi }) {
  const { peut } = usePermissions();
  const [enCours, setEnCours] = React.useState(false);
  if (!peut("report.export")) return null;
  async function exporter(format: "pdf" | "xlsx" | "csv") {
    setEnCours(true);
    const resultat = await telecharger(
      "/finance/balances/export",
      `impayes.${format}`,
      { parametres: { ...parametres, format } },
    );
    setEnCours(false);
    if (!resultat.ok) {
      toast.error("Le fichier n'a pas pu être préparé.", {
        description: resultat.message,
      });
    }
  }
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button variant="secondary" loading={enCours} loadingText="Préparation…">
          Exporter
          <ChevronDown aria-hidden="true" className="size-4" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        <DropdownMenuItem onSelect={() => void exporter("pdf")}>
          <FileText aria-hidden="true" strokeWidth={1.75} />À imprimer (PDF)
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => void exporter("xlsx")}>
          <Tableur aria-hidden="true" strokeWidth={1.75} />
          Pour Excel
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => void exporter("csv")}>
          <Tableur aria-hidden="true" strokeWidth={1.75} />
          Pour un autre tableur (CSV)
        </DropdownMenuItem>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

const RAISONS: Record<ResultatRelance["skipped"][number]["reason"], string> = {
  not_overdue: "rien n'est en retard",
  too_soon: "déjà relancée il y a moins d'une semaine",
  no_account: "aucun parent n'a de compte, appelez la famille",
};

/** Ce qui n'est pas parti se dit, sinon l'école croirait avoir écrit à tous. */
function Bilan({
  bilan,
  surFermeture,
}: {
  bilan: ResultatRelance;
  surFermeture: () => void;
}) {
  const { reminded_students: relances, skipped } = bilan;
  return (
    <Alerte
      ton={relances === 0 ? "attention" : undefined}
      titre={
        relances === 0
          ? "Aucun rappel n'est parti."
          : `Rappel envoyé pour ${pluriel(relances, "élève")}.`
      }
      action={
        <Button variant="secondary" onClick={surFermeture}>
          Fermer
        </Button>
      }
    >
      {skipped.length > 0 ? (
        <ul className="flex flex-col gap-0.5">
          {skipped.map(({ invoice, student, reason }) => (
            <li key={invoice.id}>
              {student.display_name}, facture {invoice.number} : {RAISONS[reason]}
              .
            </li>
          ))}
        </ul>
      ) : null}
    </Alerte>
  );
}

export function OngletImpayes({
  anneeId,
  classes,
}: {
  anneeId: string | undefined;
  classes: { valeur: string; libelle: string }[];
}) {
  const { peut } = usePermissions();
  const liste = useListe<SoldeEleve>(anneeId ? "/finance/balances" : null, {
    filtres: FILTRES,
    parametres: { year_id: anneeId },
  });
  const page = liste.lecture.data as PageSoldes | undefined;
  const filtres = { ...liste.valeurs, q: liste.q };
  const selection = useSelection(JSON.stringify([anneeId, filtres]));
  const [confirmation, setConfirmation] = React.useState(false);
  const [bilan, setBilan] = React.useState<ResultatRelance | null>(null);
  const relancer = useEcriture<void, ResultatRelance>({
    chemin: "/finance/invoices/reminders",
    corps: () => ({ year_id: anneeId, student_ids: [...selection.choisis] }),
    invalide: ["/finance/balances", "/finance/invoices"],
    apresSucces: (resultat) => {
      setBilan(resultat);
      setConfirmation(false);
      selection.vider();
    },
  });
  const relance = peut("invoice.update");
  const relancables = (page?.items ?? []).filter(enRetard);
  const montants = (
    solde: SoldeEleve,
    champ: "balance_minor" | "overdue_minor",
  ) =>
    solde.currency_totals.map((total) => ({
      currency: total.currency,
      montant: total[champ],
    }));
  const nombre = selection.choisis.size;
  return (
    <div className="flex flex-col gap-4">
      {page && page.totals.length > 0 ? (
        <p className="text-headline text-texte-2 tabular">
          Reste à encaisser :{" "}
          {page.totals.map((total, index) => (
            <React.Fragment key={total.currency}>
              {index > 0 ? " · " : ""}
              <span className="font-semibold text-texte-1">
                {formatMontant(total.balance_minor, total.currency)}
              </span>
              {total.overdue_minor > 0
                ? `, dont ${formatMontant(total.overdue_minor, total.currency)} en retard`
                : ""}
            </React.Fragment>
          ))}
        </p>
      ) : null}
      <ChampsPeriode
        prefixe="impayes"
        du="Échéances du"
        modifier={liste.modifier}
      />
      {bilan ? (
        <Bilan bilan={bilan} surFermeture={() => setBilan(null)} />
      ) : null}
      <TableauListe
        liste={liste}
        legende="Élèves dont un solde reste à payer"
        entite={{ singulier: "élève", pluriel: "élèves" }}
        recherche="Rechercher un élève"
        filtres={[
          {
            cle: "level",
            libelle: "Niveau",
            options: Object.entries(NIVEAUX).map(([valeur, libelle]) => ({
              valeur,
              libelle,
            })),
          },
          { cle: "class_id", libelle: "Classe", options: classes },
          EN_RETARD,
        ]}
        commandes={
          // À 360 px, les deux boutons passent sur deux lignes.
          <div className="flex min-w-0 flex-wrap items-center gap-2">
            {relance ? (
              <ChoisirLaPage
                selection={selection}
                ids={relancables.map((solde) => solde.student.id)}
              />
            ) : null}
            <Exporter
              parametres={{
                year_id: anneeId,
                ...filtres,
                sort: liste.tri
                  ? `${liste.tri.sens === "desc" ? "-" : ""}${liste.tri.cle}`
                  : undefined,
              }}
            />
          </div>
        }
        cle={(solde) => solde.student.id}
        href={(solde) =>
          `/finances/factures?q=${encodeURIComponent(solde.student.matricule)}`
        }
        colonnes={[
          {
            cle: "student",
            titre: "Élève",
            triable: true,
            rendu: (solde) => (
              <span className="inline-flex items-center gap-3">
                <Initiales
                  nom={solde.student.display_name}
                  taille="sm"
                  className="max-md:hidden"
                />
                {solde.student.display_name}
              </span>
            ),
          },
          {
            cle: "matricule",
            titre: "Matricule",
            secondaire: true,
            mobile: "precision",
            rendu: (solde) => solde.student.matricule,
          },
          {
            cle: "class",
            titre: "Classe",
            triable: true,
            rendu: (solde) => solde.class?.display_name ?? "Sans classe",
          },
          {
            cle: "oldest",
            titre: "En retard depuis",
            triable: true,
            mobile: "precision",
            rendu: (solde) =>
              solde.oldest_due_date ? formatDate(solde.oldest_due_date) : "—",
          },
          {
            cle: "reminder",
            titre: "Relancé le",
            secondaire: true,
            mobile: "precision",
            rendu: (solde) =>
              solde.last_reminder_at ? formatDate(solde.last_reminder_at) : "—",
          },
          {
            cle: "overdue",
            titre: "En retard",
            alignement: "droite",
            mobile: "precision",
            rendu: (solde) => (
              <MontantsParDevise
                montants={montants(solde, "overdue_minor")}
                vide="—"
              />
            ),
          },
          {
            cle: "balance",
            titre: "Reste à payer",
            alignement: "droite",
            mobile: "valeur",
            rendu: (solde) => (
              <MontantsParDevise montants={montants(solde, "balance_minor")} />
            ),
          },
        ]}
        actions={
          relance
            ? (solde) =>
                enRetard(solde) ? (
                  <CaseLigne
                    selection={selection}
                    id={solde.student.id}
                    libelle={`Choisir ${solde.student.display_name}`}
                  />
                ) : null
            : undefined
        }
        vide={
          <EmptyState
            title="Aucun solde à payer."
            description="Toutes les factures émises cette année sont réglées, ou aucune n'est encore émise."
          />
        }
      />
      {relance && nombre > 0 ? (
        <BarreActions resume={pluriel(nombre, "élève choisi", "élèves choisis")}>
          <Button variant="secondary" onClick={selection.vider}>
            Ne rien choisir
          </Button>
          <Button
            onClick={() => {
              relancer.reset();
              setConfirmation(true);
            }}
          >
            <BellRing aria-hidden="true" className="size-4.5" />
            Relancer
          </Button>
        </BarreActions>
      ) : null}
      <ConfirmDialog
        open={confirmation}
        onOpenChange={setConfirmation}
        title={
          nombre === 1
            ? "Relancer la famille de cet élève ?"
            : `Relancer les familles de ${nombre} élèves ?`
        }
        description={
          <>
            <p>
              Chaque parent reçoit un rappel dans l&apos;application, et par
              e-mail sauf s&apos;il l&apos;a refusé. Le message ne dit aucun
              montant.
            </p>
            <p>
              Une facture se relance une fois par semaine au plus : celles qui
              l&apos;ont déjà été sont laissées de côté.
            </p>
          </>
        }
        confirmLabel="Envoyer le rappel"
        loading={relancer.isPending}
        loadingLabel="Envoi…"
        error={relancer.error?.message}
        onConfirm={() => relancer.mutate()}
      />
    </div>
  );
}
