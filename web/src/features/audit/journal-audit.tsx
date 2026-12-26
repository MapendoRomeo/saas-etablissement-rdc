"use client";

import * as React from "react";
import { useSearchParams } from "next/navigation";
import {
  ArrowRight,
  ChevronDown,
  ChevronRight,
  CircleAlert,
  CircleSlash,
  Cog,
  FileText,
  ListFilter,
  Sheet as Tableur,
  X,
} from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { DateField } from "@/components/patterns/date-field";
import { EmptyState } from "@/components/patterns/empty-state";
import { ErrorState } from "@/components/patterns/error-state";
import { FormField } from "@/components/patterns/form-field";
import { Initiales } from "@/components/patterns/initiales";
import { EntetePage, ListeDefinitions } from "@/components/patterns/page";
import { SelecteurRecherche } from "@/components/patterns/selecteur-recherche";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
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
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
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
  type FormatExportAudit,
  type PaginationAudit,
  type ResultatAudit,
} from "@/lib/api/audit";
import { useLecture } from "@/lib/api/requetes";
import { ROUTE_BFF_UTILISATEURS, type Utilisateur } from "@/lib/api/utilisateurs";
import { formatDate, formatLongDate, formatTime } from "@/lib/format";
import { remplacerParametres } from "@/lib/navigation/url";
import { estIdentifiantUuid, normaliserPortees } from "@/lib/roles/portee";
import { usePermissions } from "@/lib/session";
import {
  DOMAINES_AUDIT,
  RESULTATS_AUDIT,
  TYPES_RESSOURCE_AUDIT,
  libelleActionAudit,
  libelleRessourceAudit,
  libelleResultatAudit,
} from "@/features/audit/actions-audit";
import {
  messageErreurAudit,
  messageExportAudit,
} from "@/features/audit/messages-audit";
import { AccesRefuse, SessionExpiree } from "@/features/compte/etats-acces";
import { jourProche } from "@/features/compte/moments";
import { Pagination } from "@/features/compte/pagination";
import { PorteeNommee } from "@/features/roles/cibles";
import { nomDepuisEmail } from "@/features/utilisateurs/identite-utilisateur";

/**
 * Journal d'audit de l'établissement (US-03-07, US-18-03, FR-AUD-001..004,
 * UX-IAM-07).
 *
 * Un journal, pas une table : les entrées sont rangées par jour et chacune dit
 * quoi, par qui, sur quoi et à quelle heure. En lecture seule (append-only),
 * avec filtres période, acteur (choisi par son nom), action, ressource,
 * résultat, cible (`?cible=<userId>` depuis la fiche utilisateur) et élément
 * (`?ressource=<id>`, posé depuis un détail), panneau de détail (résultat,
 * IP, appareil, valeurs avant/après autorisées, métadonnées JSON), pagination
 * serveur et export Excel ou CSV, protégé (`audit.read`) et audité
 * (`audit.exported`).
 * Les filtres ne portent jamais de données sensibles. Une session invalide
 * ramène à la connexion ; un manque de permission et une panne sont expliqués
 * sans message brut serveur. Limites assumées : pas de permission
 * `audit.export` dédiée, le résultat est dérivé du code d'action côté API.
 */

const TOUS_RESULTATS = "__tous_resultats__";
const PARAMETRE_CIBLE = "cible";
const PARAMETRE_RESSOURCE = "ressource";

type ChoixCode = { code: string; libelle: string; domaine?: string };

/** Chercher « paie » donne les actions de la paie : le domaine compte aussi. */
const CHOIX_ACTIONS: readonly ChoixCode[] = DOMAINES_AUDIT.flatMap((domaine) =>
  domaine.actions.map((action) => ({ ...action, domaine: domaine.libelle })),
);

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
  if (evenement.actor_email) return evenement.actor_email;
  return evenement.actor_user_id ? "Compte inconnu" : "Système";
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

function porteeAudit(evenement: EvenementAudit): React.ReactNode {
  const portees = normaliserPortees(evenement.metadata.scopes);
  if (portees && portees.length > 0) return <PorteeNommee scopes={portees} />;
  const scope = texteMetadata(evenement.metadata, "scope");
  if (scope === "tenant") return "Établissement";
  if (scope === "restricted") return "Portée restreinte";
  return null;
}

/** Filtre posé ailleurs que dans le formulaire, et qu'on retire d'un clic. */
function FiltrePose({
  libelle,
  children,
  surRetrait,
}: {
  libelle: string;
  children: React.ReactNode;
  surRetrait: () => void;
}) {
  return (
    <div className="flex flex-wrap items-center gap-2 self-start rounded-full bg-selection py-1.5 pr-1.5 pl-4 text-small text-texte-1">
      <span>{libelle}</span>
      <span className="font-semibold break-all">{children}</span>
      <Button
        type="button"
        variant="ghost"
        size="sm"
        aria-label={`Retirer ce filtre (${libelle.toLowerCase()})`}
        onClick={surRetrait}
      >
        <X aria-hidden="true" className="size-4" />
        Retirer
      </Button>
    </div>
  );
}

function enregistrerFichier(fichier: Blob, nomFichier: string) {
  try {
    if (typeof URL.createObjectURL !== "function") return;
    const url = URL.createObjectURL(fichier);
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

/** « Succès » s'écrit simplement ; un refus ou un échec se voit. */
function Resultat({ resultat }: { resultat: ResultatAudit }) {
  const libelle = libelleResultatAudit(resultat);
  if (resultat === "success") return <Statut>{libelle}</Statut>;
  return resultat === "refused" ? (
    <Statut ton="warning" icone={CircleSlash}>
      {libelle}
    </Statut>
  ) : (
    <Statut ton="danger" icone={CircleAlert}>
      {libelle}
    </Statut>
  );
}

/** La personne qui a agi, ou l'application elle-même. */
function PastilleActeur({ evenement }: { evenement: EvenementAudit }) {
  if (evenement.actor_email) {
    return <Initiales nom={nomDepuisEmail(evenement.actor_email)} />;
  }
  return (
    <span
      aria-hidden="true"
      className="inline-flex size-9 shrink-0 items-center justify-center rounded-full bg-brume text-encre-brume"
    >
      <Cog strokeWidth={1.75} className="size-4.5" />
    </span>
  );
}

/** Une adresse se lit ; d'un identifiant, la fin suffit à le reconnaître. */
function Cible({ evenement }: { evenement: EvenementAudit }) {
  const cible = cibleAudit(evenement);
  if (cible && !estIdentifiantUuid(cible)) {
    return <span className="break-all">{cible}</span>;
  }
  return (
    <span title={cible ?? undefined}>
      {libelleRessourceAudit(evenement.resource_type)}
      {cible ? (
        <span className="font-mono text-micro text-texte-3">
          {" "}
          …{cible.slice(-6)}
        </span>
      ) : null}
    </span>
  );
}

type JourAudit = { cle: string; evenements: EvenementAudit[] };

/** L'API trie du plus récent au plus ancien : un jour est une suite. */
function regrouperParJour(evenements: readonly EvenementAudit[]): JourAudit[] {
  const jours: JourAudit[] = [];
  for (const evenement of evenements) {
    const cle = formatDate(evenement.created_at);
    const dernier = jours.at(-1);
    if (dernier?.cle === cle) dernier.evenements.push(evenement);
    else jours.push({ cle, evenements: [evenement] });
  }
  return jours;
}

const JOUR_SEMAINE = new Intl.DateTimeFormat("fr-FR", {
  timeZone: "Africa/Kinshasa",
  weekday: "long",
});

function TitreJour({ iso }: { iso: string }) {
  const proche = jourProche(iso);
  const semaine = JOUR_SEMAINE.format(new Date(iso));
  const date = formatLongDate(iso);
  return (
    <h2 className="text-title font-semibold">
      {proche ?? `${semaine.charAt(0).toUpperCase()}${semaine.slice(1)}`}{" "}
      <span className="font-medium text-texte-3">
        {proche ? `${semaine} ${date}` : date}
      </span>
    </h2>
  );
}

function LigneJournal({
  evenement,
  surDetail,
}: {
  evenement: EvenementAudit;
  surDetail: () => void;
}) {
  const role = roleAudit(evenement);
  const portee = porteeAudit(evenement);
  return (
    <li className="group/entree relative -mx-3 flex items-center gap-3.5 rounded-lg px-3 py-3 transition-colors not-last:after:absolute not-last:after:inset-x-3 not-last:after:bottom-0 not-last:after:border-b not-last:after:border-separateur hover:bg-structure">
      <time
        dateTime={evenement.created_at}
        className="w-11 shrink-0 text-small text-texte-2 tabular"
      >
        {formatTime(evenement.created_at)}
      </time>
      <PastilleActeur evenement={evenement} />
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <p className="text-small font-semibold text-texte-1">
          {libelleActionAudit(evenement.action)}
        </p>
        <p className="flex flex-wrap items-center gap-x-1.5 text-small text-texte-2">
          <span className="sr-only">par </span>
          <span className="break-all text-texte-1">
            {acteurAudit(evenement)}
          </span>
          <span className="inline-flex min-w-0 items-center gap-1.5">
            <ArrowRight
              aria-hidden="true"
              className="size-3.5 shrink-0 text-texte-3"
            />
            <span className="sr-only">sur </span>
            <Cible evenement={evenement} />
          </span>
        </p>
        {role || portee ? (
          <p className="text-caption break-words text-texte-2">
            {role}
            {role && portee ? " · " : null}
            {portee}
          </p>
        ) : null}
        <span className="text-small md:hidden">
          <Resultat resultat={evenement.result} />
        </span>
      </div>
      {/* Référence pour le support : visible sur la ligne que l'on regarde. */}
      {evenement.request_id ? (
        <code className="hidden max-w-36 truncate font-mono text-micro text-texte-3 opacity-0 transition-opacity group-focus-within/entree:opacity-100 group-hover/entree:opacity-100 xl:block">
          {evenement.request_id}
        </code>
      ) : null}
      <span className="hidden w-20 shrink-0 text-small md:block">
        <Resultat resultat={evenement.result} />
      </span>
      {/* Le bouton couvre la ligne : on ouvre l'entrée d'où l'on clique. */}
      <button
        type="button"
        aria-label="Détail"
        onClick={surDetail}
        className="inline-flex size-8 shrink-0 items-center justify-center rounded-full text-texte-3 after:absolute after:inset-0 after:rounded-lg"
      >
        <ChevronRight
          aria-hidden="true"
          className="size-4 transition-transform duration-200 ease-out group-hover/entree:translate-x-0.5"
        />
      </button>
    </li>
  );
}

function BlocDonnees({
  titre,
  donnees,
  absence,
}: {
  titre: string;
  donnees: Record<string, unknown> | null;
  absence: string;
}) {
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      <h3 className="text-small font-semibold">{titre}</h3>
      {donnees ? (
        <pre className="max-h-48 overflow-auto rounded-md bg-structure p-3 font-mono text-micro break-all whitespace-pre-wrap text-texte-1">
          {JSON.stringify(donnees, null, 2)}
        </pre>
      ) : (
        <p className="text-small text-texte-2">{absence}</p>
      )}
    </div>
  );
}

function DetailEvenement({
  evenement,
  surFermeture,
  surElement,
}: {
  evenement: EvenementAudit;
  surFermeture: () => void;
  /** Ne garde au journal que ce qui concerne cet élément. */
  surElement: (id: string) => void;
}) {
  const element = evenement.resource_id;
  return (
    <Dialog
      open
      onOpenChange={(ouvert) => {
        if (!ouvert) surFermeture();
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Détail de l&apos;événement</DialogTitle>
          <DialogDescription>
            Entrée du journal d&apos;audit en lecture seule : elle ne peut être
            ni modifiée ni supprimée.
          </DialogDescription>
        </DialogHeader>
        <div className="flex items-center gap-3.5">
          <PastilleActeur evenement={evenement} />
          <div className="flex min-w-0 flex-col">
            <p className="text-headline font-semibold">
              {libelleActionAudit(evenement.action)}
            </p>
            <p className="text-small break-all text-texte-2">
              {acteurAudit(evenement)}
            </p>
          </div>
        </div>
        <ListeDefinitions
          elements={[
            {
              libelle: "Date",
              valeur: `${formatLongDate(evenement.created_at)} à ${formatTime(evenement.created_at)}`,
            },
            {
              libelle: "Résultat",
              valeur: <Resultat resultat={evenement.result} />,
            },
            {
              libelle: "Cible",
              valeur: cibleAudit(evenement) ? (
                <Cible evenement={evenement} />
              ) : (
                "Aucune"
              ),
            },
            { libelle: "Rôle", valeur: roleAudit(evenement) ?? "Aucun" },
            { libelle: "Portée", valeur: porteeAudit(evenement) ?? "Aucune" },
            {
              libelle: "Appareil",
              valeur:
                [evenement.device, evenement.ip_address]
                  .filter(Boolean)
                  .join(", ") || "Inconnu",
            },
          ]}
        />
        <div className="grid gap-4 md:grid-cols-2">
          <BlocDonnees
            titre="Valeurs avant"
            donnees={evenement.before_data}
            absence="Aucune valeur avant."
          />
          <BlocDonnees
            titre="Valeurs après"
            donnees={evenement.after_data}
            absence="Aucune valeur après."
          />
        </div>
        <p className="text-caption text-texte-2">
          Valeurs avant/après autorisées : les données sensibles (secrets,
          e-mails, téléphones, jetons) sont masquées à l&apos;écriture et ne
          sont jamais restituées en clair.
        </p>
        <details className="group/technique">
          <summary className="flex min-h-11 cursor-pointer list-none items-center gap-1.5 text-small font-semibold text-action md:min-h-8">
            <ChevronRight
              aria-hidden="true"
              className="size-4 transition-transform duration-200 ease-out group-open/technique:rotate-90"
            />
            Pour le support technique
          </summary>
          <div className="flex flex-col gap-4 pt-2">
            <ListeDefinitions
              elements={[
                {
                  libelle: "Code de l'action",
                  valeur: <code className="font-mono">{evenement.action}</code>,
                },
                {
                  libelle: "Type de ressource",
                  valeur: (
                    <code className="font-mono">{evenement.resource_type}</code>
                  ),
                },
                {
                  libelle: "Identifiant de ressource",
                  valeur: evenement.resource_id ? (
                    <code className="font-mono break-all">
                      {evenement.resource_id}
                    </code>
                  ) : null,
                },
                {
                  libelle: "Référence de la requête",
                  valeur: evenement.request_id ? (
                    <code className="font-mono break-all">
                      {evenement.request_id}
                    </code>
                  ) : null,
                },
              ]}
            />
            <BlocDonnees
              titre="Métadonnées"
              donnees={evenement.metadata}
              absence="Aucune métadonnée."
            />
          </div>
        </details>
        <DialogFooter>
          {element ? (
            <Button
              type="button"
              variant="ghost"
              onClick={() => surElement(element)}
            >
              <ListFilter aria-hidden="true" className="size-4.5" />
              Voir tout ce qui concerne cet élément
            </Button>
          ) : null}
          <Button type="button" variant="secondary" onClick={surFermeture}>
            Fermer
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export type JournalAuditProps = {
  /** Identifiant de membre transmis par `?cible=` (filtre `target_user_id`). */
  cibleInitiale?: string;
};

export function JournalAudit({ cibleInitiale }: JournalAuditProps) {
  const recherche = useSearchParams();
  const [depart] = React.useState(() => {
    const valide = (id: string | null | undefined) =>
      id && estIdentifiantUuid(id) ? id : null;
    return {
      cible: valide(cibleInitiale),
      ressource: valide(recherche.get(PARAMETRE_RESSOURCE)),
    };
  });
  const [filtres, setFiltres] = React.useState<FiltresAudit>(() => ({
    page: 1,
    page_size: TAILLE_PAGE_AUDIT,
    ...(depart.cible ? { target_user_id: depart.cible } : {}),
    ...(depart.ressource ? { resource_id: depart.ressource } : {}),
  }));
  const [cible, setCible] = React.useState<string | null>(depart.cible);
  const [ressource, setRessource] = React.useState<string | null>(
    depart.ressource,
  );
  // Sans accès aux comptes, il n'y a personne à proposer ni à nommer.
  const voitComptes = usePermissions().peut("user.read");
  const membreVise = useLecture<{ user: Utilisateur }>(
    cible && voitComptes ? `${ROUTE_BFF_UTILISATEURS}/${cible}` : null,
  );
  const [action, setAction] = React.useState<ChoixCode | null>(null);
  const [resultat, setResultat] = React.useState<string>(TOUS_RESULTATS);
  const [acteur, setActeur] = React.useState<Utilisateur | null>(null);
  const [typeRessource, setTypeRessource] = React.useState<ChoixCode | null>(
    null,
  );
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
    void charger(filtres);
  }, [charger, filtres]);

  function appliquerFiltres() {
    const filtreResultat =
      resultat === TOUS_RESULTATS ? undefined : (resultat as ResultatAudit);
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
      action: action?.code,
      result: filtreResultat,
      actor_user_id: acteur?.id,
      resource_type: typeRessource?.code,
      resource_id: ressource ?? undefined,
      from: filtreDu,
      to: filtreAu,
      target_user_id: cible ?? undefined,
    });
  }

  /** Repart de zéro, ou de ce seul élément : « tout » ce qui le concerne. */
  function reinitialiserFiltres(element: string | null = null) {
    setAction(null);
    setResultat(TOUS_RESULTATS);
    setActeur(null);
    setTypeRessource(null);
    setRessource(element);
    setDu("");
    setAu("");
    setCible(null);
    setErreurFiltres(null);
    setBanniereExport(null);
    remplacerParametres({
      [PARAMETRE_CIBLE]: null,
      [PARAMETRE_RESSOURCE]: element,
    });
    void charger({
      page: 1,
      page_size: TAILLE_PAGE_AUDIT,
      resource_id: element ?? undefined,
    });
  }

  function retirerCible() {
    setCible(null);
    setBanniereExport(null);
    remplacerParametres({ [PARAMETRE_CIBLE]: null });
    void charger({ ...filtres, page: 1, target_user_id: undefined });
  }

  function retirerRessource() {
    setRessource(null);
    setBanniereExport(null);
    remplacerParametres({ [PARAMETRE_RESSOURCE]: null });
    void charger({ ...filtres, page: 1, resource_id: undefined });
  }

  function allerPage(page: number) {
    setBanniereExport(null);
    void charger({ ...filtres, page });
  }

  async function exporter(format: FormatExportAudit) {
    if (exportEnCours) return;
    setExportEnCours(true);
    setBanniereExport(null);
    const filtresSansPagination: FiltresAudit = {
      action: filtres.action,
      result: filtres.result,
      actor_user_id: filtres.actor_user_id,
      resource_type: filtres.resource_type,
      resource_id: filtres.resource_id,
      target_user_id: filtres.target_user_id,
      from: filtres.from,
      to: filtres.to,
    };
    const resultat = await exporterEvenementsAudit(
      filtresSansPagination,
      format,
    );
    setExportEnCours(false);
    if (resultat.ok) {
      enregistrerFichier(resultat.fichier, resultat.nomFichier);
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

  if (etat.phase === "interdit") {
    return (
      <>
        <EntetePage titre="Journal d'audit" />
        <AccesRefuse>
          Vous n&apos;avez pas la permission requise pour consulter le journal
          d&apos;audit de cet établissement.
        </AccesRefuse>
      </>
    );
  }

  if (etat.phase === "expiree") {
    return (
      <>
        <EntetePage titre="Journal d'audit" />
        <SessionExpiree>
          Connectez-vous à nouveau pour consulter le journal d&apos;audit de
          votre établissement.
        </SessionExpiree>
      </>
    );
  }

  const pagination = etat.phase === "liste" ? etat.pagination : null;
  const premier = etat.phase === "liste" ? etat.evenements[0] : undefined;

  return (
    <>
      <EntetePage
        titre="Journal d'audit"
        precision={
          pagination
            ? `${new Intl.NumberFormat("fr-FR").format(pagination.total)} ${pagination.total > 1 ? "entrées" : "entrée"}`
            : undefined
        }
        contexte="Journal en lecture seule : aucune entrée ne peut être modifiée ni supprimée. Chaque export est lui-même enregistré dans le journal."
        actions={
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button
                type="button"
                variant="secondary"
                loading={exportEnCours}
                loadingText="Export en cours…"
              >
                Exporter
                <ChevronDown aria-hidden="true" className="size-4" />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem onSelect={() => void exporter("xlsx")}>
                <Tableur aria-hidden="true" strokeWidth={1.75} />
                Classeur Excel
              </DropdownMenuItem>
              <DropdownMenuItem onSelect={() => void exporter("csv")}>
                <FileText aria-hidden="true" strokeWidth={1.75} />
                Fichier CSV
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        }
      />

      {banniereExport ? (
        <Alerte
          ton={banniereExport.tone === "succes" ? "succes" : "danger"}
          titre={banniereExport.texte}
        />
      ) : null}

      <section aria-label="Filtres" className="flex flex-col gap-4">
        <div className="grid grid-cols-2 gap-4 xl:grid-cols-[minmax(0,1.6fr)_repeat(3,minmax(0,1fr))]">
          <FormField
            id="audit-action"
            label="Action"
            className="col-span-2 md:col-span-1"
          >
            {(controlProps) => (
              <SelecteurRecherche<ChoixCode>
                {...controlProps}
                options={CHOIX_ACTIONS}
                cleDe={(choix) => choix.code}
                libelleDe={(choix) => choix.libelle}
                detailDe={(choix) => choix.domaine}
                valeur={action}
                surChangement={setAction}
                invite="Toutes les actions"
                aucun="Aucune action de ce nom."
              />
            )}
          </FormField>
          <FormField
            id="audit-resultat"
            label="Résultat"
            className="col-span-2 md:col-span-1"
          >
            {(controlProps) => (
              <Select value={resultat} onValueChange={setResultat}>
                <SelectTrigger
                  id={controlProps.id}
                  aria-describedby={controlProps["aria-describedby"]}
                >
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value={TOUS_RESULTATS}>
                    Tous les résultats
                  </SelectItem>
                  {RESULTATS_AUDIT.map((entree) => (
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
        {/* Repliée, la recherche précise partage la ligne des boutons. */}
        <div className="flex flex-wrap items-center gap-x-6 gap-y-3">
          <details className="group/precis grow basis-full md:basis-auto md:open:basis-full">
            <summary className="inline-flex min-h-11 cursor-pointer list-none items-center gap-1.5 text-small font-semibold text-action md:min-h-8">
              <ChevronRight
                aria-hidden="true"
                className="size-4 transition-transform duration-200 ease-out group-open/precis:rotate-90"
              />
              Chercher une personne ou un type d&apos;élément
            </summary>
            <div className="grid gap-4 pt-3 md:grid-cols-2">
              {voitComptes ? (
                <FormField id="audit-acteur" label="Fait par">
                  {(controlProps) => (
                    <SelecteurRecherche<Utilisateur>
                      {...controlProps}
                      chemin={ROUTE_BFF_UTILISATEURS}
                      cleDe={(membre) => membre.id}
                      libelleDe={(membre) =>
                        membre.display_name ?? nomDepuisEmail(membre.email)
                      }
                      detailDe={(membre) => membre.email}
                      valeur={acteur}
                      surChangement={setActeur}
                      invite="Tout le monde"
                      aucun="Personne de ce nom."
                    />
                  )}
                </FormField>
              ) : null}
              <FormField id="audit-type-ressource" label="Type de ressource">
                {(controlProps) => (
                  <SelecteurRecherche<ChoixCode>
                    {...controlProps}
                    options={TYPES_RESSOURCE_AUDIT}
                    cleDe={(choix) => choix.code}
                    libelleDe={(choix) => choix.libelle}
                    valeur={typeRessource}
                    surChangement={setTypeRessource}
                    invite="Tous les types"
                    aucun="Aucun type de ce nom."
                  />
                )}
              </FormField>
            </div>
          </details>
          <div className="flex flex-wrap gap-2">
            <Button type="button" onClick={appliquerFiltres}>
              Appliquer les filtres
            </Button>
            <Button
              type="button"
              variant="ghost"
              onClick={() => reinitialiserFiltres()}
            >
              Réinitialiser
            </Button>
          </div>
        </div>

        {cible ? (
          <FiltrePose libelle="Membre concerné" surRetrait={retirerCible}>
            {membreVise.data?.user.email ?? "un membre de l'école"}
          </FiltrePose>
        ) : null}
        {ressource ? (
          <FiltrePose libelle="Un seul élément" surRetrait={retirerRessource}>
            {premier ? <Cible evenement={premier} /> : "celui de l'événement"}
          </FiltrePose>
        ) : null}

        {erreurFiltres ? (
          <p role="alert" className="text-small font-medium text-danger">
            {erreurFiltres}
          </p>
        ) : null}
      </section>

      {etat.phase === "chargement" ? (
        <SkeletonTable rows={8} label="Chargement du journal d'audit…" />
      ) : null}

      {etat.phase === "panne" ? (
        <ErrorState
          description="Le chargement du journal d'audit n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
          requestId={etat.requestId}
          onRetry={() => {
            void charger(filtres);
          }}
        />
      ) : null}

      {etat.phase === "liste" && etat.evenements.length === 0 ? (
        <EmptyState
          title="Aucun événement ne correspond aux filtres."
          description="Élargissez la période ou réinitialisez les filtres."
        />
      ) : null}

      {etat.phase === "liste" && etat.evenements.length > 0 ? (
        <div className="flex animate-page flex-col gap-9">
          {regrouperParJour(etat.evenements).map((jour) => (
            <section key={jour.cle} className="flex flex-col gap-2">
              <TitreJour iso={jour.evenements[0]!.created_at} />
              <ul className="flex flex-col">
                {jour.evenements.map((evenement) => (
                  <LigneJournal
                    key={evenement.id}
                    evenement={evenement}
                    surDetail={() => setDetail(evenement)}
                  />
                ))}
              </ul>
            </section>
          ))}
          <Pagination
            libelle="Pagination du journal d'audit"
            page={etat.pagination.page}
            pages={etat.pagination.total_pages}
            surPage={allerPage}
          />
        </div>
      ) : null}

      {detail ? (
        <DetailEvenement
          evenement={detail}
          surFermeture={() => setDetail(null)}
          surElement={(id) => {
            setDetail(null);
            reinitialiserFiltres(id);
          }}
        />
      ) : null}
    </>
  );
}
