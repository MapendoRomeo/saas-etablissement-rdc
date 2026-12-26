"use client";

/**
 * Menu d'export : tout le rapport en PDF ou dans un classeur Excel, ou un seul
 * tableau. Un export trop long se prépare en arrière-plan et se suit dans la page.
 */

import * as React from "react";
import { ChevronDown, Clock, FileText, Sheet as Tableur } from "lucide-react";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { LigneListe, ListeGroupee } from "@/components/patterns/liste-groupee";
import { Statut } from "@/components/patterns/status-badge";
import { formatTaille } from "@/components/patterns/televersement";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import { formatEntier, pluriel } from "@/features/reporting/affichage";
import type {
  CodeRapport,
  ExportRapport,
  FormatExport,
  Rapport,
} from "@/features/reporting/types";
import {
  appelApi,
  telecharger,
  type EchecApi,
  type ParametresApi,
} from "@/lib/api/client";
import { ErreurApi, useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { usePermissions } from "@/lib/session";

export type DemandeExport = {
  report: CodeRapport;
  format: FormatExport;
  table?: string;
  filters: Record<string, string>;
};

const NOMS_FORMATS: Record<FormatExport, string> = {
  pdf: "PDF",
  xlsx: "Excel",
  csv: "CSV",
};

/** Refus d'un export, avec ce qui était demandé. */
export type ExportRefuse = { echec: EchecApi; demande: DemandeExport };

export function MenuExport({
  rapport,
  parametres,
  surRefus,
}: {
  rapport: Rapport;
  parametres: ParametresApi;
  surRefus: (refus: ExportRefuse | null) => void;
}) {
  const [enCours, setEnCours] = React.useState(false);
  const [tableur, setTableur] = React.useState<FormatExport>("xlsx");
  if (!rapport.export.allowed) return null;
  // Une page au-delà de la dernière est vide, pas la liste.
  const tableaux = rapport.tables.filter(({ rows, page }) => rows.length || page);
  if (tableaux.length === 0) return null;

  async function exporter(format: FormatExport, table?: string) {
    setEnCours(true);
    surRefus(null);
    const resultat = await telecharger(
      `/reports/${rapport.report}/export`,
      `rapport-${rapport.report}.${format}`,
      { parametres: { ...parametres, format, table } },
    );
    setEnCours(false);
    if (resultat.ok) return;
    const filters = Object.fromEntries(
      Object.entries(parametres)
        .filter(([, valeur]) => valeur)
        .map(([cle, valeur]) => [cle, String(valeur)]),
    );
    surRefus({
      echec: resultat,
      demande: { report: rapport.report, format, table, filters },
    });
  }

  const { xlsx, pdf } = rapport.export.max_rows;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button loading={enCours} loadingText="Préparation…">
          Exporter
          <ChevronDown aria-hidden="true" className="size-4" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end">
        <DropdownMenuItem onSelect={() => void exporter("pdf")}>
          <FileText aria-hidden="true" strokeWidth={1.75} />
          Rapport complet (PDF)
        </DropdownMenuItem>
        <DropdownMenuItem onSelect={() => void exporter("xlsx")}>
          <Tableur aria-hidden="true" strokeWidth={1.75} />
          Rapport complet (Excel)
        </DropdownMenuItem>
        <DropdownMenuSeparator />
        <DropdownMenuLabel>Un seul tableau, au format</DropdownMenuLabel>
        <DropdownMenuRadioGroup
          aria-label="Format du tableau"
          value={tableur}
          onValueChange={(format) => setTableur(format as FormatExport)}
          className="grid grid-cols-2 gap-1 px-1.5 pb-1"
        >
          {(["xlsx", "csv"] as const).map((format) => (
            <DropdownMenuRadioItem
              key={format}
              value={format}
              // Choisir le format ne ferme pas le menu : il reste à dire quoi.
              onSelect={(evenement) => evenement.preventDefault()}
            >
              {NOMS_FORMATS[format]}
            </DropdownMenuRadioItem>
          ))}
        </DropdownMenuRadioGroup>
        {[...tableaux, ...rapport.lists].map(({ code, title }) => (
          <DropdownMenuItem
            key={code}
            onSelect={() => void exporter(tableur, code)}
          >
            <Tableur aria-hidden="true" strokeWidth={1.75} />
            {title}
          </DropdownMenuItem>
        ))}
        <p className="max-w-72 px-3 pt-2 pb-1.5 text-caption text-texte-2">
          Un export reprend les filtres affichés et est inscrit au journal
          d&apos;audit. Au-delà de {formatEntier(pdf)} lignes en PDF ou de{" "}
          {formatEntier(xlsx)} en Excel et en CSV, il se prépare en
          arrière-plan.
        </p>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

/** Demande un gros fichier, après confirmation de l'identité. */
function usePreparation(apresSucces?: () => void) {
  const demander = useEcriture<DemandeExport, { id: string }>({
    chemin: ({ report }) => `/reports/${report}/exports`,
    corps: ({ format, table, filters }) => ({ format, table, filters }),
    idempotente: true,
    invalide: ["/reports/exports"],
    succes: "Préparation lancée. Une notification vous dira quand le fichier est prêt.",
    apresSucces,
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "report.export",
    "Un fichier de cette taille réunit les données de nombreuses personnes : confirmez votre identité.",
  );
  const [erreur, setErreur] = React.useState<ErreurApi | null>(null);
  async function lancer(demande: DemandeExport) {
    setErreur(null);
    try {
      await executer(() => demander.mutateAsync(demande));
    } catch (echec) {
      if (!(echec instanceof ErreurApi)) throw echec;
      setErreur(echec);
    }
  }
  return { lancer, enCours: demander.isPending, erreur, dialogue };
}

/** Un export trop long n'est pas une panne : on propose de le préparer. */
export function RefusExport({
  refus: { echec, demande },
  surPrepare,
}: {
  refus: ExportRefuse;
  surPrepare: () => void;
}) {
  const preparation = usePreparation(surPrepare);
  const tropLong = echec.code === "EXPORT_TOO_LARGE";
  const bouton = tropLong ? (
    <Button
      loading={preparation.enCours}
      loadingText="Envoi…"
      onClick={() => void preparation.lancer(demande)}
    >
      Préparer le fichier
    </Button>
  ) : undefined;
  if (tropLong && !preparation.erreur) {
    return (
      <>
        <Alerte ton="attention" titre={echec.message} action={bouton}>
          Ou préparez ce fichier en arrière-plan : vous pouvez continuer à
          travailler, une notification vous dira quand il est prêt.
        </Alerte>
        {preparation.dialogue}
      </>
    );
  }
  const { message, details, statut, requestId } = preparation.erreur ?? echec;
  return (
    <>
      <AlerteErreur
        titre={message}
        details={details}
        // Une règle métier s'explique seule ; une panne se signale.
        requestId={statut >= 500 ? requestId : undefined}
        action={bouton}
      />
      {preparation.dialogue}
    </>
  );
}

const RELECTURE_MS = 5_000;
const FICHIERS_MAX = 5;

/** Seules ces listes peuvent dépasser un export remis aussitôt. */
const LISTES: Record<string, string> = {
  students: "Liste des élèves",
  by_student: "Par élève",
  payments: "Journal des encaissements",
  invoices: "Factures",
  credit_notes: "Avoirs",
  refunds: "Remboursements",
  expenses: "Dépenses",
  employees: "Liste du personnel",
  teaching_load: "Charge des enseignants",
  by_employee: "Par employé",
};

/**
 * Télécharge un fichier préparé par son adresse signée, demandée au moment du
 * clic : elle expire en quelques minutes. Rend l'échec, s'il y en a un.
 */
async function telechargerFichier(id: string): Promise<EchecApi | null> {
  const reponse = await appelApi<{ url: string; file_name: string }>(
    "GET",
    `/reports/exports/${id}/download`,
  );
  if (!reponse.ok) return reponse;
  const lien = document.createElement("a");
  lien.href = reponse.donnees.url;
  lien.rel = "noopener noreferrer";
  lien.download = reponse.donnees.file_name;
  document.body.append(lien);
  lien.click();
  lien.remove();
  return null;
}

function detailDe(fichier: ExportRapport): string {
  const nature = NOMS_FORMATS[fichier.format];
  const lignes = pluriel(fichier.row_count ?? 0, "ligne", "lignes");
  const jour = fichier.expires_at ? formatDate(fichier.expires_at) : "";
  switch (fichier.status) {
    case "completed":
      return `${nature} · ${lignes} · ${formatTaille(fichier.size_bytes ?? 0)} · disponible jusqu'au ${jour}`;
    case "expired":
      return `${nature} · ${lignes} · effacé le ${jour}`;
    case "failed":
      return `Échec. ${fichier.error ?? ""}`;
    default:
      return `${nature} · demandé le ${formatDate(fichier.requested_at)}`;
  }
}

/** Fichiers préparés en arrière-plan, relus tant que l'un d'eux est attendu. */
export function FichiersPrepares({
  nomDe,
}: {
  nomDe: (rapport: CodeRapport) => string;
}) {
  const { peut } = usePermissions();
  const [enCours, setEnCours] = React.useState(false);
  const [refus, setRefus] = React.useState<{
    id: string;
    echec: EchecApi;
  } | null>(null);
  const preparation = usePreparation();
  const lecture = useLecture<{ items: ExportRapport[] }>(
    peut("report.export") ? "/reports/exports" : null,
    { intervalle: enCours ? RELECTURE_MS : false },
  );
  const fichiers = (lecture.data?.items ?? [])
    .filter(({ status, expires_at }) => status !== "completed" || expires_at)
    // Un fichier prêt ou attendu reste visible, même derrière des échecs.
    .filter(
      ({ status }, rang) =>
        rang < FICHIERS_MAX || (status !== "failed" && status !== "expired"),
    );
  const attendu = fichiers.some(
    ({ status }) => status === "queued" || status === "running",
  );
  if (attendu !== enCours) setEnCours(attendu);

  if (lecture.isError && !lecture.data) {
    return (
      <AlerteErreur
        titre="Vos fichiers préparés n'ont pas pu être lus."
        action={
          <Button variant="secondary" onClick={() => void lecture.refetch()}>
            Réessayer
          </Button>
        }
      />
    );
  }
  if (fichiers.length === 0) return null;
  const probleme = refus?.echec.message ?? preparation.erreur?.message;
  return (
    <div
      id="fichiers"
      aria-live="polite"
      className="flex scroll-mt-24 flex-col gap-3"
    >
      <ListeGroupee titre="Fichiers préparés">
        {fichiers.map((fichier) => {
          const { id, report, format, table, filters, status } = fichier;
          const liste = table ? LISTES[table] : undefined;
          const titre = liste ? `${nomDe(report)}, ${liste}` : nomDe(report);
          // Droits changés ou échéance passée depuis la lecture de la liste.
          const retire = refus?.id === id && refus.echec.statut === 409;
          return (
            <LigneListe
              key={id}
              icone={format === "pdf" ? FileText : Tableur}
              titre={titre}
              detail={detailDe(fichier)}
              valeur={
                status === "queued" || status === "running" ? (
                  <Statut ton="info" icone={Clock}>
                    En préparation
                  </Statut>
                ) : undefined
              }
              actions={
                fichier.downloadable && !retire ? (
                  <Button
                    variant="secondary"
                    aria-label={`Télécharger ${titre}`}
                    onClick={async () => {
                      const echec = await telechargerFichier(id);
                      setRefus(echec && { id, echec });
                    }}
                  >
                    Télécharger
                  </Button>
                ) : retire || status === "failed" || status === "expired" ? (
                  <Button
                    variant="secondary"
                    aria-label={`Recommencer ${titre}`}
                    disabled={preparation.enCours}
                    onClick={() => {
                      setRefus(null);
                      void preparation.lancer({
                        report,
                        format,
                        table: table ?? undefined,
                        filters,
                      });
                    }}
                  >
                    Recommencer
                  </Button>
                ) : undefined
              }
            />
          );
        })}
      </ListeGroupee>
      {probleme ? <AlerteErreur titre={probleme} /> : null}
      {preparation.dialogue}
    </div>
  );
}
