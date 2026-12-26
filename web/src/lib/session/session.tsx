"use client";

/**
 * Session de l'utilisateur dans l'interface : qui il est, dans quel
 * établissement, avec quelles permissions.
 *
 * Ces permissions ne servent qu'à l'affichage (masquer ce qui serait refusé) ;
 * l'API vérifie chaque appel. Les écrans ne sont rendus qu'une fois la session
 * chargée : `useSession()` n'est donc jamais vide.
 */

import * as React from "react";
import { useQueryClient } from "@tanstack/react-query";
import { ErreurSession } from "@/components/shell/erreur-session";
import { DialogueSessionExpiree } from "@/components/shell/session-expiree";
import { VerrouInactivite } from "@/features/auth/verrou-inactivite";
import {
  CODE_SESSION_INVALIDE,
  EVENEMENT_SESSION_EXPIREE,
} from "@/lib/api/client";
import { cleLecture, useLecture } from "@/lib/api/requetes";
import { naviguerVers, urlConnexion } from "@/lib/navigation";
import { permissionsDe, type Permissions } from "@/lib/session/permissions";
import type { Session } from "@/lib/session/types";

const ContexteSession = React.createContext<Session | null>(null);

export type FournisseurSessionProps = {
  children: React.ReactNode;
  /** Affiché pendant la lecture de la session. */
  chargement?: React.ReactNode;
  /** Session imposée, sans appel réseau (tests). */
  valeur?: Session;
};

export function FournisseurSession({
  children,
  chargement = null,
  valeur,
}: FournisseurSessionProps) {
  if (valeur) {
    return (
      <ContexteSession.Provider value={valeur}>
        {children}
      </ContexteSession.Provider>
    );
  }
  return (
    <SessionDistante chargement={chargement}>{children}</SessionDistante>
  );
}

const identiteDe = (session: Session) =>
  `${session.user.id} ${session.tenant.id}`;

function SessionDistante({
  children,
  chargement,
}: {
  children: React.ReactNode;
  chargement: React.ReactNode;
}) {
  const client = useQueryClient();
  const lecture = useLecture<Session>("/me", { fraicheur: 60_000 });
  const [expiree, setExpiree] = React.useState(false);
  const session = lecture.data;
  // La page est à la première personne lue, dans son école. Si une autre s'est connectée
  // depuis un autre onglet, la page part, et rien de ce qu'elle montrait ne se voit d'ici
  // là : ne jamais mélanger.
  const [titulaire, setTitulaire] = React.useState<string>();
  const identite = session && identiteDe(session);
  if (identite && !titulaire) setTitulaire(identite);
  const etrangere = Boolean(identite && titulaire && identite !== titulaire);
  React.useEffect(() => {
    if (etrangere) naviguerVers("/espace");
  }, [etrangere]);
  const sansSession =
    !session && lecture.error?.code === CODE_SESSION_INVALIDE;

  // Aucune session à l'ouverture : rien à préserver, direction la connexion.
  React.useEffect(() => {
    if (sansSession) naviguerVers(urlConnexion());
  }, [sansSession]);

  // En cours de travail, au contraire, l'écran reste affiché : une saisie non
  // enregistrée ne doit pas disparaître dans une redirection.
  React.useEffect(() => {
    if (!session) return;
    const signaler = () => setExpiree(true);
    window.addEventListener(EVENEMENT_SESSION_EXPIREE, signaler);
    return () =>
      window.removeEventListener(EVENEMENT_SESSION_EXPIREE, signaler);
  }, [session]);

  /** Relit la session ; `true` si c'est toujours la même personne dans la même école. */
  const memeSession = React.useCallback(async () => {
    const relue = await lecture.refetch();
    if (relue.error || !relue.data) return false;
    if (identiteDe(relue.data) !== titulaire) return false;
    setExpiree(false);
    return true;
  }, [lecture, titulaire]);

  /** Session retrouvée après une coupure : les lectures refusées entre-temps se refont. */
  const reprendre = React.useCallback(async () => {
    if (!(await memeSession())) return false;
    await client.invalidateQueries({
      predicate: ({ queryKey }) => queryKey[1] !== cleLecture("/me")[1],
    });
    return true;
  }, [client, memeSession]);

  if (etrangere) return chargement;
  if (!session) {
    if (lecture.error && !sansSession) {
      return (
        <ErreurSession
          erreur={lecture.error}
          surNouvelEssai={() => void lecture.refetch()}
        />
      );
    }
    return chargement;
  }

  const sessionEteinte = (
    <DialogueSessionExpiree ouvert={expiree} surVerification={reprendre} />
  );
  return (
    <ContexteSession.Provider value={session}>
      {children}
      {session.idle_lock ? (
        // Déverrouiller ne relit que la session : un formulaire dont la fiche a changé
        // repartirait à neuf, et sa saisie serait perdue.
        <VerrouInactivite session={session} surVerification={memeSession}>
          {sessionEteinte}
        </VerrouInactivite>
      ) : (
        sessionEteinte
      )}
    </ContexteSession.Provider>
  );
}

export function useSession(): Session {
  const session = React.useContext(ContexteSession);
  if (!session) {
    throw new Error("useSession doit être appelé sous FournisseurSession.");
  }
  return session;
}

/**
 * Permissions de l'utilisateur, pour l'affichage.
 *
 * @example const { peut } = usePermissions(); peut("student.create")
 */
export function usePermissions(): Permissions {
  const session = useSession();
  return React.useMemo(() => permissionsDe(session), [session]);
}

export type SiPermissionProps = {
  /** Code requis, ou liste de codes dont un seul suffit. */
  code: string | readonly string[];
  children: React.ReactNode;
  sinon?: React.ReactNode;
};

/**
 * N'affiche son contenu que si l'action est permise.
 *
 * @example <SiPermission code="student.create"><Button>…</Button></SiPermission>
 */
export function SiPermission({
  code,
  children,
  sinon = null,
}: SiPermissionProps) {
  const { peutUn } = usePermissions();
  return peutUn(typeof code === "string" ? [code] : code) ? children : sinon;
}
