"use client";

import * as React from "react";
import { ShieldCheck, UserPlus, X } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { EmptyState } from "@/components/patterns/empty-state";
import {
  ChampRechercheListe,
  MenuFiltre,
  type FiltreListe,
} from "@/components/patterns/liste";
import { EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau, type Colonne } from "@/components/patterns/tableau";
import { useTriLocal } from "@/components/patterns/tri-local";
import { Button } from "@/components/ui/button";
import {
  listerUtilisateurs,
  type InvitationEnAttente,
  type Utilisateur,
} from "@/lib/api/utilisateurs";
import { naviguerVers } from "@/lib/navigation";
import { SiPermission } from "@/lib/session/session";
import { AccesRefuse, SessionExpiree } from "@/features/compte/etats-acces";
import { momentEnPhrase, momentLisible } from "@/features/compte/moments";
import { Pagination } from "@/features/compte/pagination";
import { StatutUtilisateurListe } from "@/features/utilisateurs/badge-statut-utilisateur";
import { IdentiteUtilisateur } from "@/features/utilisateurs/identite-utilisateur";

/**
 * Liste des utilisateurs de l'établissement (US-03-05, FR-IAM-001, FR-IAM-011,
 * UX-IAM-01).
 *
 * Les membres (adresse, propriétaire ou membre, statut, dernière connexion) se
 * cherchent et se filtrent ; toute la ligne mène à la fiche, où rôles et
 * portées se gèrent avec effet immédiat (US-03-06). Les invitations en attente
 * tiennent à côté, sans jamais montrer de jeton. Une session invalide ramène à
 * la connexion ; un manque de permission et une panne sont expliqués sans
 * message brut serveur.
 */

type Etat =
  | { phase: "chargement" }
  | {
      phase: "liste";
      utilisateurs: Utilisateur[];
      invitations: InvitationEnAttente[];
    }
  | { phase: "expiree" }
  | { phase: "interdit" }
  | { phase: "panne"; requestId?: string };

const FILTRE_STATUT: FiltreListe = {
  cle: "status",
  libelle: "Filtrer par statut",
  options: [
    { libelle: "Actif", valeur: "active" },
    { libelle: "Invité", valeur: "invited" },
    { libelle: "Désactivé", valeur: "suspended" },
    { libelle: "Archivé", valeur: "archived" },
  ],
};

const FILTRE_ROLE: FiltreListe = {
  cle: "role",
  libelle: "Filtrer par rôle",
  options: [
    { libelle: "Propriétaire", valeur: "owner" },
    { libelle: "Membre", valeur: "member" },
  ],
};

const PAR_PAGE = 20;

/** L'API ne donne que le code du rôle ; ceux-ci ont un accent ou un article. */
const NOMS_ROLES: Record<string, string> = {
  BIBLIOTHECAIRE: "Bibliothécaire",
  DIRECTEUR_DISCIPLINES: "Directeur des disciplines",
  DIRECTEUR_ETUDES: "Directeur des études",
  ELEVE: "Élève",
  PREFET_ETUDES: "Préfet des études",
};

function RoleInvite({ code }: { code: string }) {
  return (
    <span className="font-medium text-texte-1 lowercase first-letter:uppercase">
      {NOMS_ROLES[code] ?? code.replaceAll("_", " ")}
    </span>
  );
}

const COLONNES: readonly Colonne<Utilisateur>[] = [
  {
    cle: "email",
    titre: "Utilisateur",
    triable: true,
    rendu: ({ email }) => <IdentiteUtilisateur email={email} />,
  },
  {
    cle: "role",
    titre: "Rôle",
    rendu: ({ is_owner }) =>
      is_owner ? (
        <Statut ton="info" icone={ShieldCheck} className="align-bottom">
          Propriétaire
        </Statut>
      ) : (
        <Statut>Membre</Statut>
      ),
  },
  {
    cle: "status",
    titre: "Statut",
    triable: true,
    rendu: ({ status }) => <StatutUtilisateurListe statut={status} />,
  },
  {
    cle: "last_login_at",
    titre: "Dernière connexion",
    alignement: "droite",
    triable: true,
    rendu: ({ last_login_at }) => (
      <span className="text-texte-2">
        {last_login_at ? momentLisible(last_login_at) : "Jamais"}
      </span>
    ),
  },
];

const VALEURS_DE_TRI = {
  email: ({ email }: Utilisateur) => email,
  status: ({ status }: Utilisateur) => status,
  last_login_at: ({ last_login_at }: Utilisateur) => last_login_at,
};

function Entete({
  nombre,
  contexte,
}: {
  nombre?: number;
  contexte?: string;
}) {
  return (
    <EntetePage
      titre="Utilisateurs"
      precision={nombre}
      // Largeur de lecture : la phrase passe à la ligne, l'action reste à droite.
      contexte={
        contexte ? <span className="max-w-texte">{contexte}</span> : undefined
      }
      actions={
        <SiPermission code="user.create">
          <Button
            type="button"
            onClick={() => naviguerVers("/administration/utilisateurs/inviter")}
          >
            <UserPlus aria-hidden="true" className="size-4.5" />
            Inviter un utilisateur
          </Button>
        </SiPermission>
      }
    />
  );
}

function Invitations({
  invitations,
}: {
  invitations: readonly InvitationEnAttente[];
}) {
  return (
    <section
      aria-labelledby="invitations-en-attente-titre"
      className="flex flex-col gap-3"
    >
      <h2
        id="invitations-en-attente-titre"
        className="text-title font-semibold"
      >
        Invitations en attente ({invitations.length})
      </h2>
      {invitations.length === 0 ? (
        <div className="flex flex-col gap-1 text-small">
          <p className="font-semibold">Aucune invitation en attente</p>
          <p className="text-texte-2">
            Toutes les invitations émises ont été acceptées, révoquées ou ont
            expiré.
          </p>
        </div>
      ) : (
        <ul className="flex flex-col gap-4">
          {invitations.map((invitation) => (
            <li key={invitation.id} className="text-small">
              <IdentiteUtilisateur email={invitation.email} attendue>
                <span className="flex flex-wrap gap-x-1.5 text-caption font-normal text-texte-2">
                  <RoleInvite code={invitation.role_code} />
                  <span>
                    · expire {momentEnPhrase(invitation.expires_at)}
                  </span>
                </span>
              </IdentiteUtilisateur>
            </li>
          ))}
        </ul>
      )}
      <p className="text-caption text-texte-2">
        Le lien d&apos;activation est transmis uniquement par e-mail : aucun
        jeton n&apos;est affiché ici.
      </p>
    </section>
  );
}

function Membres({ utilisateurs }: { utilisateurs: readonly Utilisateur[] }) {
  const { lignes, tri, surTri } = useTriLocal(utilisateurs, VALEURS_DE_TRI);
  const [recherche, setRecherche] = React.useState("");
  const [statut, setStatut] = React.useState<string | null>(null);
  const [role, setRole] = React.useState<string | null>(null);
  const [page, setPage] = React.useState(1);

  const filtree = recherche !== "" || statut !== null || role !== null;
  const requete = recherche.toLowerCase();
  const retenus = lignes.filter(
    (membre) =>
      membre.email.toLowerCase().includes(requete) &&
      (statut === null || membre.status === statut) &&
      (role === null || membre.is_owner === (role === "owner")),
  );
  const pages = Math.max(1, Math.ceil(retenus.length / PAR_PAGE));
  const courante = Math.min(page, pages);
  const visibles = retenus.slice(
    (courante - 1) * PAR_PAGE,
    courante * PAR_PAGE,
  );

  const chercher = React.useCallback((valeur: string) => {
    setRecherche(valeur);
    setPage(1);
  }, []);

  function effacer() {
    setRecherche("");
    setStatut(null);
    setRole(null);
    setPage(1);
  }

  return (
    <div className="flex min-w-0 flex-col gap-3">
      <div className="flex flex-wrap items-center gap-2">
        <ChampRechercheListe
          valeur={recherche}
          surChangement={chercher}
          invite="Rechercher par e-mail…"
        />
        <MenuFiltre
          filtre={FILTRE_STATUT}
          valeur={statut ?? ""}
          surChangement={(valeur) => {
            setStatut(valeur);
            setPage(1);
          }}
        />
        <MenuFiltre
          filtre={FILTRE_ROLE}
          valeur={role ?? ""}
          surChangement={(valeur) => {
            setRole(valeur);
            setPage(1);
          }}
        />
        {filtree ? (
          <>
            <Button type="button" variant="ghost" onClick={effacer}>
              <X aria-hidden="true" className="size-4" />
              Effacer
            </Button>
            <p role="status" className="ml-auto text-small text-texte-2 tabular">
              {retenus.length} sur {utilisateurs.length}
            </p>
          </>
        ) : null}
      </div>
      {visibles.length === 0 ? (
        <EmptyState
          title="Aucun utilisateur ne correspond aux critères."
          action={
            <Button type="button" variant="secondary" onClick={effacer}>
              Effacer les filtres
            </Button>
          }
        />
      ) : (
        <Tableau
          legende="Utilisateurs de l'établissement"
          colonnes={COLONNES}
          lignes={visibles}
          tri={tri}
          surTri={(cle) => {
            surTri(cle);
            setPage(1);
          }}
          cle={({ id }) => id}
          href={({ id }) => `/administration/utilisateurs/${id}`}
        />
      )}
      <Pagination
        libelle="Pagination des utilisateurs"
        page={courante}
        pages={pages}
        surPage={setPage}
      />
    </div>
  );
}

export function ListeUtilisateurs() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const lanceRef = React.useRef(false);

  const charger = React.useCallback(async () => {
    setEtat({ phase: "chargement" });
    const resultat = await listerUtilisateurs();
    if (resultat.ok) {
      setEtat({
        phase: "liste",
        utilisateurs: resultat.utilisateurs,
        invitations: resultat.invitations,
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
    void charger();
  }, [charger]);

  if (etat.phase === "chargement") {
    return (
      <>
        <Entete />
        <SkeletonTable rows={8} label="Chargement des utilisateurs…" />
      </>
    );
  }

  if (etat.phase === "panne") {
    return (
      <>
        <Entete />
        <ErrorState
          description="Le chargement des utilisateurs n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
          requestId={etat.requestId}
          onRetry={() => {
            void charger();
          }}
        />
      </>
    );
  }

  if (etat.phase === "interdit") {
    return (
      <>
        <EntetePage titre="Utilisateurs" />
        <AccesRefuse>
          Vous n&apos;avez pas la permission requise pour gérer les utilisateurs
          de cet établissement.
        </AccesRefuse>
      </>
    );
  }

  if (etat.phase === "expiree") {
    return (
      <>
        <EntetePage titre="Utilisateurs" />
        <SessionExpiree>
          Connectez-vous à nouveau pour gérer les utilisateurs de votre
          établissement.
        </SessionExpiree>
      </>
    );
  }

  const { utilisateurs, invitations } = etat;
  const membres = utilisateurs.length > 1 ? "membres" : "membre";

  return (
    <>
      <Entete
        nombre={utilisateurs.length}
        contexte={`${utilisateurs.length} ${membres} dans l'établissement. Ouvrez la fiche d'un membre pour lui attribuer ou retirer un rôle dans une portée donnée, avec effet immédiat.`}
      />
      <div className="grid gap-x-12 gap-y-10 xl:grid-cols-[minmax(0,1fr)_18rem]">
        <Membres utilisateurs={utilisateurs} />
        <Invitations invitations={invitations} />
      </div>
    </>
  );
}
