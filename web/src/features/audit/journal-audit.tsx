"use client";

import * as React from "react";
import { CircleAlert, Download, Eye, ShieldCheck } from "lucide-react";
import {
  DataTable,
  type DataTableColumnDef,
} from "@/components/patterns/data-table";
import { DateField } from "@/components/patterns/date-field";
import { ErrorState } from "@/components/patterns/error-state";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  TAILLE_PAGE_AUDIT,
  exporterEvenementsAudit,
  listerEvenementsAudit,
  type EvenementAudit,
  type FiltresAudit,
  type PaginationAudit,
} from "@/lib/api/audit";
import { formatDate, formatTime } from "@/lib/format";
import { naviguerVers } from "@/lib/navigation";
import { decrirePortee, estIdentifiantUuid, normaliserPortees } from "@/lib/roles/portee";
import {
  ACTIONS_AUDIT,
  libelleActionAudit,
} from "@/features/audit/actions-audit";
import {
  messageErreurAudit,
  messageExportAudit,
} from "@/features/audit/messages-audit";

/**
 * Journal d'audit de l'établissement (US-03-07, FR-AUD-001..004, UX-IAM-07).
 *
 * `DataTable` en lecture seule (append-only) : date, acteur, action, cible,
 * rôle/portée et `request_id`, avec filtre par action, plage de dates et
 * cible (`?cible=<userId>` depuis la fiche utilisateur), panneau de détail
 * (métadonnées JSON), pagination serveur et export CSV si autorisé
 * (`audit.read`, export journalisé `audit.exported`). Les filtres ne portent
 * jamais de données sensibles. Une session invalide ramène à la connexion ;
 * un manque de permission et une panne sont expliqués sans message brut
 * serveur. Limites assumées (US-18-01/03) : ni IP ni appareil, pas de
 * permission `audit.export` dédiée, filtres limités à action, acteur,
 * ressource, cible et dates.
 */

const TOUTES_ACTIONS = "__toutes__";

type Etat =
  | { phase: "chargement" }
  | {
      phase: "liste";
      evenements: EvenementAudit[];
      pagination: PaginationAudit;
    }
  | { phase: "expiree" }
  | { phase: "interdit" }
  | { phase: "panne"; requestId?: string };

type BanniereExport = { tone: "succes" | "erreur"; texte: string };

function texteMetadata(
  metadata: Record<string, unknown>,
  cle: string,
): string | null {
  const valeur = metadata[cle];
  return typeof valeur === "string" && valeur.trim() !== "" ? valeur : null;
}

function acteurAudit(evenement: EvenementAudit): string {
  return evenement.actor_email ?? evenement.actor_user_id ?? "Système";
}

function cibleAudit(evenement: EvenementAudit): string | null {
  return (
    texteMetadata(evenement.metadata, "email_masked") ??
    texteMetadata(evenement.metadata, "user_id") ??
    evenement.resource_id
  );
}

function roleAudit(evenement: EvenementAudit): string | null {
  return (
    texteMetadata(evenement.metadata, "role_name") ??
    texteMetadata(evenement.metadata, "role_code")
  );
}

function porteeAudit(evenement: EvenementAudit): string | null {
  const brutes = evenement.metadata.scopes;
  if (Array.isArray(brutes) && brutes.length > 0) {
    const portees = normaliserPortees(brutes);
    if (portees && portees.length > 0) return decrirePortee(portees);
  }
  const scope = texteMetadata(evenement.metadata, "scope");
  if (scope === "tenant") return "Établissement";
  if (scope === "restricted") return "Portée restreinte";
  return null;
}

function resumeRolePortee(evenement: EvenementAudit): string | null {
  const role = roleAudit(evenement);
  const portee = porteeAudit(evenement);
  if (role && portee) return `${role} · ${portee}`;
  return role ?? portee;
}

function telechargerFichierCsv(contenu: string, nomFichier: string) {
  try {
    if (typeof URL.createObjectURL !== "function") return;
    const blob = new Blob([contenu], { type: "text/csv;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const lien = document.createElement("a");
    lien.href = url;
    lien.download = nomFichier;
    document.body.appendChild(lien);
    lien.click();
    lien.remove();
    if (typeof URL.revokeObjectURL === "function") {
      URL.revokeObjectURL(url);
    }
  } catch {
    // Téléchargement indisponible : le message de succès reste affiché.
  }
}

function Banniere({ banniere }: { banniere: BanniereExport }) {
  const succes = banniere.tone === "succes";
  return (
    <div
      role={succes ? "status" : "alert"}
      data-slot={succes ? "export-audit-succes" : "export-audit-erreur"}
      className={
        succes
          ? "flex items-start gap-3 rounded-md border border-success-600 bg-success-bg px-4 py-3"
          : "flex items-start gap-3 rounded-md border border-danger-600 bg-danger-bg px-4 py-3"
      }
    >
      {succes ? (
        <ShieldCheck
          aria-hidden="true"
          className="mt-0.5 size-5 shrink-0 text-success-600"
        />
      ) : (
        <CircleAlert
          aria-hidden="true"
          className="mt-0.5 size-5 shrink-0 text-danger-600"
        />
      )}
      <p className="text-small text-neutral-950">{banniere.texte}</p>
    </div>
  );
}

function LigneDetail({
  libelle,
  children,
}: {
  libelle: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex flex-wrap gap-1">
      <dt className="font-medium text-neutral-950">{libelle} :</dt>
      <dd className="break-all text-neutral-700">{children}</dd>
    </div>
  );
}

export type JournalAuditProps = {
  /** Identifiant de membre transmis par `?cible=` (filtre `target_user_id`). */
  cibleInitiale?: string;
};

export function JournalAudit({ cibleInitiale }: JournalAuditProps) {
  const cibleValide =
    cibleInitiale && estIdentifiantUuid(cibleInitiale) ? cibleInitiale : null;
  const [filtres, setFiltres] = React.useState<FiltresAudit>(() => ({
    page: 1,
    page_size: TAILLE_PAGE_AUDIT,
    ...(cibleValide ? { target_user_id: cibleValide } : {}),
  }));
  const [cible, setCible] = React.useState<string | null>(cibleValide);
  const [action, setAction] = React.useState<string>(TOUTES_ACTIONS);
  const [du, setDu] = React.useState("");
  const [au, setAu] = React.useState("");
  const [erreurFiltres, setErreurFiltres] = React.useState<string | null>(null);
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const [detail, setDetail] = React.useState<EvenementAudit | null>(null);
  const [exportEnCours, setExportEnCours] = React.useState(false);
  const [banniereExport, setBanniereExport] =
    React.useState<BanniereExport | null>(null);
  const requeteRef = React.useRef(0);
  const lanceRef = React.useRef(false);

  const charger = React.useCallback(async (prochains: FiltresAudit) => {
    const numero = ++requeteRef.current;
    setFiltres(prochains);
    setEtat({ phase: "chargement" });
    const resultat = await listerEvenementsAudit(prochains);
    if (numero !== requeteRef.current) return;
    if (resultat.ok) {
      setEtat({
        phase: "liste",
        evenements: resultat.evenements,
        pagination: resultat.pagination,
      });
      return;
    }
    if (resultat.code === "SESSION_INVALID") {
      setEtat({ phase: "expiree" });
      return;
    }
    if (resultat.code === "FORBIDDEN") {
      setEtat({ phase: "interdit" });
      return;
    }
    setEtat({ phase: "panne", requestId: resultat.requestId });
  }, []);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void charger({
      page: 1,
      page_size: TAILLE_PAGE_AUDIT,
      ...(cibleValide ? { target_user_id: cibleValide } : {}),
    });
  }, [charger, cibleValide]);

  function appliquerFiltres() {
    const filtreAction = action === TOUTES_ACTIONS ? undefined : action;
    const filtreDu = du.trim() === "" ? undefined : du.trim();
    const filtreAu = au.trim() === "" ? undefined : au.trim();
    if (filtreDu && filtreAu && filtreAu < filtreDu) {
      setErreurFiltres(
        "La date de fin doit être postérieure ou égale à la date de début.",
      );
      return;
    }
    setErreurFiltres(null);
    setBanniereExport(null);
    void charger({
      page: 1,
      page_size: TAILLE_PAGE_AUDIT,
      action: filtreAction,
      from: filtreDu,
      to: filtreAu,
      target_user_id: cible ?? undefined,
    });
  }

  function reinitialiserFiltres() {
    setAction(TOUTES_ACTIONS);
    setDu("");
    setAu("");
    setCible(null);
    setErreurFiltres(null);
    setBanniereExport(null);
    void charger({ page: 1, page_size: TAILLE_PAGE_AUDIT });
  }

  function retirerCible() {
    setCible(null);
    setBanniereExport(null);
    void charger({
      ...filtres,
      page: 1,
      page_size: TAILLE_PAGE_AUDIT,
      target_user_id: undefined,
    });
  }

  function allerPage(page: number) {
    setBanniereExport(null);
    void charger({ ...filtres, page });
  }

  async function exporter() {
    if (exportEnCours) return;
    setExportEnCours(true);
    setBanniereExport(null);
    const filtresSansPagination: FiltresAudit = {
      action: filtres.action,
      actor_user_id: filtres.actor_user_id,
      resource_type: filtres.resource_type,
      resource_id: filtres.resource_id,
      target_user_id: filtres.target_user_id,
      from: filtres.from,
      to: filtres.to,
    };
    const resultat = await exporterEvenementsAudit(filtresSansPagination);
    setExportEnCours(false);
    if (resultat.ok) {
      telechargerFichierCsv(resultat.csv, resultat.nomFichier);
      setBanniereExport({
        tone: "succes",
        texte: messageExportAudit(resultat.entrees),
      });
      // L'export est journalisé (`audit.exported`) : la liste est rechargée.
      void charger(filtres);
      return;
    }
    if (resultat.code === "SESSION_INVALID") {
      setEtat({ phase: "expiree" });
      return;
    }
    setBanniereExport({
      tone: "erreur",
      texte: messageErreurAudit(resultat.code),
    });
  }

  if (etat.phase === "chargement") {
    return (
      <div className="flex flex-col gap-4">
        {banniereExport ? <Banniere banniere={banniereExport} /> : null}
        <p role="status" className="text-small text-neutral-700">
          Chargement du journal d&apos;audit…
        </p>
      </div>
    );
  }

  if (etat.phase === "panne") {
    return (
      <ErrorState
        description="Le chargement du journal d'audit n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
        requestId={etat.requestId}
        onRetry={() => {
          void charger(filtres);
        }}
      />
    );
  }

  if (etat.phase === "interdit") {
    return (
      <div className="flex flex-col gap-4">
        <div
          role="alert"
          data-slot="acces-refuse"
          className="flex items-start gap-3 rounded-md border border-danger-600 bg-danger-bg px-4 py-4"
        >
          <CircleAlert
            aria-hidden="true"
            className="mt-0.5 size-5 shrink-0 text-danger-600"
          />
          <div className="flex flex-1 flex-col gap-1">
            <p className="text-small font-semibold text-neutral-950">
              Accès non autorisé
            </p>
            <p className="text-small text-neutral-700">
              Vous n&apos;avez pas la permission requise pour consulter le
              journal d&apos;audit de cet établissement.
            </p>
          </div>
        </div>
        <div>
          <Button
            type="button"
            variant="secondary"
            onClick={() => naviguerVers("/espace")}
          >
            Retour à mon espace
          </Button>
        </div>
      </div>
    );
  }

  if (etat.phase === "expiree") {
    return (
      <div className="flex flex-col gap-4">
        <div
          role="alert"
          data-slot="session-expiree"
          className="flex items-start gap-3 rounded-md border border-danger-600 bg-danger-bg px-4 py-4"
        >
          <CircleAlert
            aria-hidden="true"
            className="mt-0.5 size-5 shrink-0 text-danger-600"
          />
          <div className="flex flex-1 flex-col gap-1">
            <p className="text-small font-semibold text-neutral-950">
              Votre session n&apos;est pas valide.
            </p>
            <p className="text-small text-neutral-700">
              Connectez-vous à nouveau pour consulter le journal d&apos;audit
              de votre établissement.
            </p>
          </div>
        </div>
        <Button
          type="button"
          className="w-full"
          onClick={() => naviguerVers("/connexion")}
        >
          Se connecter
        </Button>
      </div>
    );
  }

  const { evenements, pagination } = etat;

  const colonnes: DataTableColumnDef<EvenementAudit>[] = [
    {
      accessorKey: "created_at",
      header: "Date",
      cell: ({ row }) => (
        <span className="text-small text-neutral-700">
          le {formatDate(row.original.created_at)} à{" "}
          {formatTime(row.original.created_at)}
        </span>
      ),
    },
    {
      id: "acteur",
      accessorFn: (ligne) => acteurAudit(ligne),
      header: "Acteur",
      cell: ({ row }) => (
        <span className="text-small break-words text-neutral-950">
          {acteurAudit(row.original)}
        </span>
      ),
    },
    {
      accessorKey: "action",
      header: "Action",
      cell: ({ row }) => (
        <div className="flex flex-col gap-0.5">
          <span className="text-small font-medium text-neutral-950">
            {libelleActionAudit(row.original.action)}
          </span>
          <code className="text-caption text-neutral-700">
            {row.original.action}
          </code>
        </div>
      ),
    },
    {
      id: "cible",
      accessorFn: (ligne) => cibleAudit(ligne) ?? "",
      header: "Cible",
      cell: ({ row }) => (
        <span className="text-small break-all text-neutral-700">
          {cibleAudit(row.original) ?? "—"}
        </span>
      ),
    },
    {
      id: "role",
      accessorFn: (ligne) => resumeRolePortee(ligne) ?? "",
      header: "Rôle / portée",
      cell: ({ row }) => (
        <span className="text-small text-neutral-700">
          {resumeRolePortee(row.original) ?? "—"}
        </span>
      ),
    },
    {
      accessorKey: "request_id",
      header: "Request ID",
      cell: ({ row }) =>
        row.original.request_id ? (
          <code className="text-caption break-all text-neutral-700">
            {row.original.request_id}
          </code>
        ) : (
          <span className="text-small text-neutral-700">—</span>
        ),
    },
  ];

  return (
    <div className="flex flex-col gap-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <Button
          type="button"
          variant="secondary"
          onClick={() => naviguerVers("/espace")}
        >
          Retour à mon espace
        </Button>
      </div>

      {banniereExport ? <Banniere banniere={banniereExport} /> : null}

      <section
        aria-labelledby="filtres-audit-titre"
        className="flex flex-col gap-3"
      >
        <h2
          id="filtres-audit-titre"
          className="text-body font-semibold text-neutral-950"
        >
          Filtres
        </h2>
        <div className="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
          <FormField id="audit-action" label="Action">
            {(controlProps) => (
              <Select value={action} onValueChange={setAction}>
                <SelectTrigger
                  id={controlProps.id}
                  aria-describedby={controlProps["aria-describedby"]}
                >
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value={TOUTES_ACTIONS}>
                    Toutes les actions
                  </SelectItem>
                  {ACTIONS_AUDIT.map((entree) => (
                    <SelectItem key={entree.code} value={entree.code}>
                      {entree.libelle}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            )}
          </FormField>
          <FormField id="audit-du" label="Du">
            <DateField
              value={du}
              max={au || undefined}
              onChange={(evenement) => setDu(evenement.target.value)}
            />
          </FormField>
          <FormField id="audit-au" label="Au">
            <DateField
              value={au}
              min={du || undefined}
              onChange={(evenement) => setAu(evenement.target.value)}
            />
          </FormField>
        </div>

        {cible ? (
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-caption text-neutral-700">
              Membre ciblé :
            </span>
            <code className="rounded-sm bg-neutral-100 px-2 py-1 font-mono text-caption break-all text-neutral-950">
              {cible}
            </code>
            <Button
              type="button"
              variant="ghost"
              size="sm"
              onClick={retirerCible}
            >
              Retirer ce filtre
            </Button>
          </div>
        ) : null}

        {erreurFiltres ? (
          <p role="alert" className="text-caption text-danger-600">
            {erreurFiltres}
          </p>
        ) : null}

        <div className="flex flex-wrap gap-2">
          <Button type="button" onClick={appliquerFiltres}>
            Appliquer les filtres
          </Button>
          <Button
            type="button"
            variant="secondary"
            onClick={reinitialiserFiltres}
          >
            Réinitialiser
          </Button>
          <Button
            type="button"
            variant="secondary"
            loading={exportEnCours}
            loadingText="Export en cours…"
            onClick={() => {
              void exporter();
            }}
          >
            <Download aria-hidden="true" className="size-4" />
            Exporter en CSV
          </Button>
        </div>
      </section>

      <section className="flex flex-col gap-3">
        <p className="text-caption text-neutral-700">
          Journal en lecture seule : aucune entrée ne peut être modifiée ni
          supprimée. Chaque export CSV est lui-même enregistré dans le journal.
        </p>
        <DataTable
          columns={colonnes}
          data={evenements}
          caption="Journal d'audit de l'établissement"
          getRowId={(ligne) => ligne.id}
          getRowLabel={(ligne) =>
            `${libelleActionAudit(ligne.action)} — ${acteurAudit(ligne)}`
          }
          entityLabel="entrée"
          totalCount={pagination.total}
          pageSize={TAILLE_PAGE_AUDIT}
          searchable={false}
          emptyMessage="Aucun événement ne correspond aux filtres."
          rowActions={(ligne) => (
            <Button
              type="button"
              variant="secondary"
              size="sm"
              onClick={() => setDetail(ligne)}
            >
              <Eye aria-hidden="true" className="size-4" />
              Détail
            </Button>
          )}
          renderMobileCard={(ligne) => (
            <div className="flex flex-col gap-2">
              <div className="flex flex-wrap items-start justify-between gap-2">
                <span className="text-small font-semibold text-neutral-950">
                  {libelleActionAudit(ligne.action)}
                </span>
                <span className="text-caption text-neutral-700">
                  le {formatDate(ligne.created_at)} à{" "}
                  {formatTime(ligne.created_at)}
                </span>
              </div>
              <dl className="flex flex-col gap-1 text-caption text-neutral-700">
                <div className="flex flex-wrap gap-1">
                  <dt className="font-medium text-neutral-950">Acteur :</dt>
                  <dd className="break-words">{acteurAudit(ligne)}</dd>
                </div>
                <div className="flex flex-wrap gap-1">
                  <dt className="font-medium text-neutral-950">Cible :</dt>
                  <dd className="break-all">{cibleAudit(ligne) ?? "—"}</dd>
                </div>
                <div className="flex flex-wrap gap-1">
                  <dt className="font-medium text-neutral-950">
                    Rôle / portée :
                  </dt>
                  <dd>{resumeRolePortee(ligne) ?? "—"}</dd>
                </div>
                <div className="flex flex-wrap gap-1">
                  <dt className="font-medium text-neutral-950">
                    Request ID :
                  </dt>
                  <dd className="break-all">{ligne.request_id ?? "—"}</dd>
                </div>
              </dl>
              <Button
                type="button"
                variant="secondary"
                size="sm"
                className="self-start"
                onClick={() => setDetail(ligne)}
              >
                <Eye aria-hidden="true" className="size-4" />
                Détail
              </Button>
            </div>
          )}
        />

        {pagination.total_pages > 1 ? (
          <nav
            aria-label="Pagination du journal d'audit"
            className="flex flex-wrap items-center gap-2"
          >
            <Button
              type="button"
              variant="secondary"
              size="sm"
              disabled={pagination.page <= 1}
              onClick={() => allerPage(pagination.page - 1)}
            >
              Précédent
            </Button>
            <span className="text-small text-neutral-700">
              Page {pagination.page} sur {pagination.total_pages}
            </span>
            <Button
              type="button"
              variant="secondary"
              size="sm"
              disabled={pagination.page >= pagination.total_pages}
              onClick={() => allerPage(pagination.page + 1)}
            >
              Suivant
            </Button>
          </nav>
        ) : null}
      </section>

      {detail ? (
        <Dialog
          open
          onOpenChange={(ouvert) => {
            if (!ouvert) setDetail(null);
          }}
        >
          <DialogContent size="md">
            <DialogHeader>
              <DialogTitle>Détail de l&apos;événement</DialogTitle>
              <DialogDescription>
                Entrée du journal d&apos;audit en lecture seule : elle ne peut
                être ni modifiée ni supprimée.
              </DialogDescription>
            </DialogHeader>
            <dl className="flex flex-col gap-2 text-small">
              <LigneDetail libelle="Date">
                le {formatDate(detail.created_at)} à{" "}
                {formatTime(detail.created_at)}
              </LigneDetail>
              <LigneDetail libelle="Acteur">
                {acteurAudit(detail)}
              </LigneDetail>
              <LigneDetail libelle="Action">
                {libelleActionAudit(detail.action)}{" "}
                <code className="text-caption text-neutral-700">
                  ({detail.action})
                </code>
              </LigneDetail>
              <LigneDetail libelle="Type de ressource">
                <code>{detail.resource_type}</code>
              </LigneDetail>
              <LigneDetail libelle="Identifiant de ressource">
                {detail.resource_id ?? "—"}
              </LigneDetail>
              <LigneDetail libelle="Cible">
                {cibleAudit(detail) ?? "—"}
              </LigneDetail>
              <LigneDetail libelle="Rôle">
                {roleAudit(detail) ?? "—"}
              </LigneDetail>
              <LigneDetail libelle="Portée">
                {porteeAudit(detail) ?? "—"}
              </LigneDetail>
              <LigneDetail libelle="Request ID">
                {detail.request_id ?? "—"}
              </LigneDetail>
            </dl>
            <div className="flex flex-col gap-1">
              <h3 className="text-small font-semibold text-neutral-950">
                Métadonnées
              </h3>
              <pre className="max-h-64 overflow-auto rounded-sm border border-neutral-200 bg-neutral-50 p-3 font-mono text-caption break-all whitespace-pre-wrap text-neutral-950">
                {JSON.stringify(detail.metadata, null, 2)}
              </pre>
            </div>
            <DialogFooter>
              <Button
                type="button"
                variant="secondary"
                onClick={() => setDetail(null)}
              >
                Fermer
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      ) : null}
    </div>
  );
}
