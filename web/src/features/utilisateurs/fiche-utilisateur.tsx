"use client";

import * as React from "react";
import * as TabsPrimitive from "@radix-ui/react-tabs";
import {
  Archive,
  CircleSlash,
  Plus,
  Shield,
  ShieldCheck,
  UserMinus,
} from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { ErrorState } from "@/components/patterns/error-state";
import { Initiales } from "@/components/patterns/initiales";
import { EntetePage, ListeDefinitions } from "@/components/patterns/page";
import { PastilleGlissante } from "@/components/patterns/pastille-glissante";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { StatusBadge, Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import {
  archiverUtilisateur,
  desactiverUtilisateur,
  lireUtilisateur,
  listerRolesUtilisateur,
  listerSessionsUtilisateur,
  retirerRoleUtilisateur,
  revoquerSessionsUtilisateur,
  type RoleAttribution,
  type RolesMembre,
  type SessionMembre,
  type Utilisateur,
} from "@/lib/api/utilisateurs";
import { AccesRefuse, SessionExpiree } from "@/features/compte/etats-acces";
import { momentLisible } from "@/features/compte/moments";
import { TableauAppareils } from "@/features/compte/tableau-appareils";
import { DomainesDuRole } from "@/features/roles/droits-lisibles";
import { formatDate, formatTime } from "@/lib/format";
import { naviguerVers } from "@/lib/navigation";
import { decrirePortee } from "@/lib/roles/portee";
import { BadgeStatutUtilisateur } from "@/features/utilisateurs/badge-statut-utilisateur";
import { DialogueAttributionRole } from "@/features/utilisateurs/dialogue-attribution-role";
import { nomDepuisEmail } from "@/features/utilisateurs/identite-utilisateur";
import {
  messageErreurAttributionRole,
  messageErreurUtilisateur,
  messageSessionsRevoquees,
} from "@/features/utilisateurs/messages-utilisateurs";

/**
 * Fiche d'un utilisateur de l'établissement (US-03-05, US-03-06, FR-IAM-003,
 * FR-IAM-007, FR-IAM-009, FR-IAM-011, FR-IAM-013, FR-IAM-015, UX-IAM-03/06).
 *
 * En-tête : identité, statut et indicateur propriétaire. Onglet Rôles :
 * liste des rôles attribués (rôle, portée, auteur, date), attribution d'un
 * rôle système ou personnalisé dans une portée (dialogue, `?role=…`
 * présélectionne le rôle) et retrait avec confirmation — effet immédiat sans
 * attendre l'expiration du jeton, opérations auditées. Onglet Sessions :
 * sessions actives avec révocation immédiate. Onglet Audit : lien vers le
 * journal d'audit filtré sur ce membre (`/administration/audit?cible=<id>`,
 * US-03-07). Actions de cycle de vie : désactivation avec
 * confirmation simple, archivage logique avec saisie exacte de l'adresse
 * e-mail (l'historique et l'audit sont conservés, aucune suppression
 * physique). Les refus métier sont traduits en français sans afficher le
 * message brut du serveur.
 */

type Etat =
  | { phase: "chargement" }
  | {
      phase: "pret";
      utilisateur: Utilisateur;
      sessions: SessionMembre[];
    }
  | { phase: "expiree" }
  | { phase: "introuvable" }
  | { phase: "interdit" }
  | { phase: "panne"; requestId?: string };

type Onglet = "roles" | "sessions" | "audit";
type Dialogue = "aucun" | "desactiver" | "archiver" | "sessions";

type EtatRoles =
  | { phase: "inactif" }
  | { phase: "chargement" }
  | { phase: "pret"; donnees: RolesMembre }
  | { phase: "interdit" }
  | { phase: "panne"; requestId?: string };

const ONGLETS: Array<{ id: Onglet; libelle: string }> = [
  { id: "roles", libelle: "Rôles" },
  { id: "sessions", libelle: "Sessions" },
  { id: "audit", libelle: "Audit" },
];

type ResultatChargement =
  | { ok: true; utilisateur: Utilisateur; sessions: SessionMembre[] }
  | {
      ok: false;
      expiree: boolean;
      introuvable: boolean;
      interdit: boolean;
      requestId?: string;
    };

function classerEchec(code: string, requestId?: string) {
  return {
    ok: false as const,
    expiree: code === "SESSION_INVALID",
    introuvable: code === "USER_NOT_FOUND",
    interdit: code === "FORBIDDEN",
    requestId,
  };
}

async function chargerFiche(userId: string): Promise<ResultatChargement> {
  const utilisateur = await lireUtilisateur(userId);
  if (!utilisateur.ok) return classerEchec(utilisateur.code, utilisateur.requestId);
  const sessions = await listerSessionsUtilisateur(userId);
  if (!sessions.ok) return classerEchec(sessions.code, sessions.requestId);
  return {
    ok: true,
    utilisateur: utilisateur.utilisateur,
    sessions: sessions.sessions,
  };
}

function messageSuccesTransition(
  transition: "desactiver" | "archiver",
  sessionsRevoked: number,
): string {
  if (transition === "desactiver") {
    return `Compte désactivé. ${messageSessionsRevoquees(sessionsRevoked)}`;
  }
  const suffixe =
    sessionsRevoked > 0 ? ` ${messageSessionsRevoquees(sessionsRevoked)}` : "";
  return `Compte archivé. L'historique et l'audit sont conservés.${suffixe}`;
}

/** Un rôle attribué : ce qu'il ouvre, où il vaut, qui l'a donné et quand. */
function LigneRoleAttribue({
  role,
  desactive,
  surRetrait,
}: {
  role: RoleAttribution;
  desactive: boolean;
  surRetrait: () => void;
}) {
  return (
    <article
      data-slot="role-attribution"
      className="flex flex-wrap items-start justify-between gap-x-8 gap-y-3 py-5"
    >
      <div className="flex min-w-0 flex-1 basis-72 flex-col gap-2.5">
        <div className="flex flex-wrap items-baseline gap-x-2.5">
          <h3 className="text-headline font-semibold">{role.role_name}</h3>
          <code className="font-mono text-micro break-all text-texte-3">
            {role.role_code}
          </code>
        </div>
        <p className="flex flex-wrap items-center gap-x-4 gap-y-1 text-small text-texte-2">
          <span>
            {role.kind === "system" ? "Rôle système" : "Rôle personnalisé"}
          </span>
          <span>
            <span className="text-texte-3">Portée :</span>{" "}
            <span className="font-medium break-all text-texte-1">
              {decrirePortee(role.scopes)}
            </span>
          </span>
          {role.secondary_only ? (
            <Statut ton="info" icone={Shield}>
              Secondaire uniquement
            </Statut>
          ) : null}
          {role.active ? null : (
            <Statut ton="neutral" icone={CircleSlash}>
              Rôle désactivé
            </Statut>
          )}
        </p>
        {role.permissions.length > 0 ? (
          <DomainesDuRole
            permissions={role.permissions}
            libelle={`Domaines ouverts par le rôle ${role.role_name}`}
          />
        ) : null}
        <p className="text-caption text-texte-2">
          <span>
            Attribué le {formatDate(role.assigned_at)} à{" "}
            {formatTime(role.assigned_at)}
          </span>{" "}
          par{" "}
          <code
            title={role.assigned_by}
            className="inline-block max-w-24 truncate align-bottom font-mono text-micro text-texte-3"
          >
            {role.assigned_by}
          </code>
        </p>
      </div>
      <Button
        type="button"
        variant="danger"
        size="sm"
        disabled={desactive}
        aria-label={`Retirer le rôle ${role.role_name} (${role.role_code})`}
        onClick={surRetrait}
      >
        <UserMinus aria-hidden="true" className="size-4" />
        Retirer le rôle
      </Button>
    </article>
  );
}

export function FicheUtilisateur({
  userId,
  roleInitial,
}: {
  userId: string;
  /** Code de rôle présélectionné depuis `?role=…` (UX-IAM-06). */
  roleInitial?: string;
}) {
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const [onglet, setOnglet] = React.useState<Onglet>(() =>
    roleInitial && roleInitial.trim() !== "" ? "roles" : "sessions",
  );
  const [etatRoles, setEtatRoles] = React.useState<EtatRoles>({
    phase: "inactif",
  });
  const [dialogue, setDialogue] = React.useState<Dialogue>("aucun");
  const [dialogueAttribution, setDialogueAttribution] = React.useState(
    () => Boolean(roleInitial && roleInitial.trim() !== ""),
  );
  const [roleARetirer, setRoleARetirer] =
    React.useState<RoleAttribution | null>(null);
  const [enAction, setEnAction] = React.useState(false);
  const [erreurDialogue, setErreurDialogue] = React.useState<string | null>(
    null,
  );
  const [succes, setSucces] = React.useState<string | null>(null);
  const lanceRef = React.useRef(false);
  const rolesLancesRef = React.useRef(false);

  const charger = React.useCallback(async () => {
    setEtat({ phase: "chargement" });
    const resultat = await chargerFiche(userId);
    if (resultat.ok) {
      setEtat({
        phase: "pret",
        utilisateur: resultat.utilisateur,
        sessions: resultat.sessions,
      });
      return;
    }
    if (resultat.expiree) {
      setEtat({ phase: "expiree" });
      return;
    }
    if (resultat.introuvable) {
      setEtat({ phase: "introuvable" });
      return;
    }
    if (resultat.interdit) {
      setEtat({ phase: "interdit" });
      return;
    }
    setEtat({ phase: "panne", requestId: resultat.requestId });
  }, [userId]);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void charger();
  }, [charger]);

  const chargerRoles = React.useCallback(async () => {
    setEtatRoles({ phase: "chargement" });
    const resultat = await listerRolesUtilisateur(userId);
    if (resultat.ok) {
      setEtatRoles({ phase: "pret", donnees: resultat.rolesMembre });
      return;
    }
    if (resultat.code === "SESSION_INVALID") {
      setEtat({ phase: "expiree" });
      return;
    }
    if (resultat.code === "FORBIDDEN") {
      setEtatRoles({ phase: "interdit" });
      return;
    }
    setEtatRoles({ phase: "panne", requestId: resultat.requestId });
  }, [userId]);

  const rafraichirRoles = React.useCallback(async () => {
    const resultat = await listerRolesUtilisateur(userId);
    if (resultat.ok) {
      setEtatRoles({ phase: "pret", donnees: resultat.rolesMembre });
      return;
    }
    if (resultat.code === "SESSION_INVALID") {
      setEtat({ phase: "expiree" });
      return;
    }
    if (resultat.code === "FORBIDDEN") {
      setEtatRoles({ phase: "interdit" });
      return;
    }
    setEtatRoles({ phase: "panne", requestId: resultat.requestId });
  }, [userId]);

  React.useEffect(() => {
    if (onglet !== "roles") return;
    if (etat.phase !== "pret") return;
    if (rolesLancesRef.current) return;
    rolesLancesRef.current = true;
    void chargerRoles();
  }, [onglet, etat, chargerRoles]);

  function surAttribution(attribution: RoleAttribution) {
    setDialogueAttribution(false);
    setSucces(
      `Rôle « ${attribution.role_name} » attribué. L'attribution prend effet immédiatement.`,
    );
    void rafraichirRoles();
  }

  function surSessionExpireeAttribution() {
    setDialogueAttribution(false);
    setEtat({ phase: "expiree" });
  }

  function demanderRetraitRole(role: RoleAttribution) {
    setErreurDialogue(null);
    setSucces(null);
    setRoleARetirer(role);
  }

  function fermerRetraitRole(ouvert: boolean) {
    if (!ouvert && !enAction) {
      setRoleARetirer(null);
      setErreurDialogue(null);
    }
  }

  async function confirmerRetraitRole() {
    if (enAction || !roleARetirer) return;
    setEnAction(true);
    setErreurDialogue(null);
    try {
      const resultat = await retirerRoleUtilisateur(userId, roleARetirer.id);
      if (resultat.ok) {
        const nom = roleARetirer.role_name;
        setRoleARetirer(null);
        setSucces(
          `Rôle « ${nom} » retiré. Le retrait est effectif immédiatement.`,
        );
        await rafraichirRoles();
        return;
      }
      if (resultat.code === "SESSION_INVALID") {
        setRoleARetirer(null);
        setEtat({ phase: "expiree" });
        return;
      }
      setErreurDialogue(messageErreurAttributionRole(resultat.code));
    } finally {
      setEnAction(false);
    }
  }

  function ouvrirDialogue(type: Exclude<Dialogue, "aucun">) {
    setErreurDialogue(null);
    setSucces(null);
    setDialogue(type);
  }

  function fermerDialogue(ouvert: boolean) {
    if (!ouvert) {
      setDialogue("aucun");
      setErreurDialogue(null);
    }
  }

  async function confirmerTransition(transition: "desactiver" | "archiver") {
    if (enAction) return;
    setEnAction(true);
    setErreurDialogue(null);
    try {
      const resultat =
        transition === "desactiver"
          ? await desactiverUtilisateur(userId)
          : await archiverUtilisateur(userId);
      if (resultat.ok) {
        setDialogue("aucun");
        setSucces(messageSuccesTransition(transition, resultat.sessionsRevoked));
        setEtat((precedent) =>
          precedent.phase === "pret"
            ? {
                phase: "pret",
                utilisateur: resultat.utilisateur,
                sessions: [],
              }
            : precedent,
        );
        return;
      }
      if (resultat.code === "SESSION_INVALID") {
        setDialogue("aucun");
        setEtat({ phase: "expiree" });
        return;
      }
      setErreurDialogue(messageErreurUtilisateur(resultat.code));
    } finally {
      setEnAction(false);
    }
  }

  async function confirmerRevocationSessions() {
    if (enAction) return;
    setEnAction(true);
    setErreurDialogue(null);
    try {
      const resultat = await revoquerSessionsUtilisateur(userId);
      if (resultat.ok) {
        setDialogue("aucun");
        setSucces(`Sessions révoquées. ${messageSessionsRevoquees(resultat.sessionsRevoked)}`);
        const sessions = await listerSessionsUtilisateur(userId);
        if (sessions.ok) {
          setEtat((precedent) =>
            precedent.phase === "pret"
              ? { ...precedent, sessions: sessions.sessions }
              : precedent,
          );
        } else if (sessions.code === "SESSION_INVALID") {
          setEtat({ phase: "expiree" });
        }
        return;
      }
      if (resultat.code === "SESSION_INVALID") {
        setDialogue("aucun");
        setEtat({ phase: "expiree" });
        return;
      }
      setErreurDialogue(messageErreurUtilisateur(resultat.code));
    } finally {
      setEnAction(false);
    }
  }

  if (etat.phase === "chargement") {
    return <SkeletonTable rows={5} label="Chargement de la fiche utilisateur…" />;
  }

  if (etat.phase === "panne") {
    return (
      <>
        <EntetePage titre="Fiche utilisateur" />
        <ErrorState
          description="Le chargement de la fiche utilisateur n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
          requestId={etat.requestId}
          onRetry={() => {
            void charger();
          }}
        />
      </>
    );
  }

  if (etat.phase === "introuvable") {
    return (
      <EmptyState
        title="Utilisateur introuvable"
        description="Cet utilisateur est introuvable dans cet établissement."
        action={
          <Button
            type="button"
            variant="secondary"
            onClick={() => naviguerVers("/administration/utilisateurs")}
          >
            Retour à la liste des utilisateurs
          </Button>
        }
      />
    );
  }

  if (etat.phase === "interdit") {
    return (
      <>
        <EntetePage titre="Fiche utilisateur" />
        <AccesRefuse>
          Vous n&apos;avez pas la permission requise pour consulter les
          utilisateurs de cet établissement.
        </AccesRefuse>
      </>
    );
  }

  if (etat.phase === "expiree") {
    return (
      <>
        <EntetePage titre="Fiche utilisateur" />
        <SessionExpiree>
          Connectez-vous à nouveau pour consulter cet utilisateur.
        </SessionExpiree>
      </>
    );
  }

  const { utilisateur, sessions } = etat;
  const desactivationPossible =
    utilisateur.status !== "suspended" && utilisateur.status !== "archived";
  const archivagePossible = utilisateur.status !== "archived";

  return (
    <>
      <EntetePage
        titre={utilisateur.email}
        avant={
          <Initiales nom={nomDepuisEmail(utilisateur.email)} taille="lg" />
        }
        contexte={
          <span className="flex flex-wrap items-center gap-2">
            <BadgeStatutUtilisateur statut={utilisateur.status} />
            {utilisateur.is_owner ? (
              <StatusBadge tone="info" icon={ShieldCheck}>
                Propriétaire
              </StatusBadge>
            ) : null}
          </span>
        }
        actions={
          <Button
            type="button"
            variant="secondary"
            // Au téléphone, la barre d'outils porte déjà ce retour.
            className="max-md:hidden"
            onClick={() => naviguerVers("/administration/utilisateurs")}
          >
            Retour à la liste
          </Button>
        }
      />

      {succes ? <Alerte ton="succes" titre={succes} /> : null}

      <div className="grid gap-10 xl:grid-cols-[minmax(0,1fr)_17rem]">
        <TabsPrimitive.Root
          value={onglet}
          onValueChange={(valeur) => setOnglet(valeur as Onglet)}
          className="flex min-w-0 flex-col gap-6"
        >
          {/* Mêmes capsules que `Onglets` ; l'onglet ouvert dépend ici de
              `?role=…`, pas de l'adresse. */}
          <TabsPrimitive.List
            aria-label="Détails de l'utilisateur"
            className="relative -mx-1 flex max-w-full gap-1 self-start overflow-x-auto rounded-full bg-structure p-1 [scrollbar-width:none]"
          >
            <PastilleGlissante
              selecteur='[data-state="active"]'
              cle={onglet}
              className="bg-encre"
            />
            {ONGLETS.map((element) => (
              <TabsPrimitive.Trigger
                key={element.id}
                value={element.id}
                className="relative inline-flex min-h-11 shrink-0 items-center rounded-full px-4 text-small font-semibold text-texte-2 transition-colors duration-200 hover:text-texte-1 focus-visible:-outline-offset-3 data-[state=active]:text-sur-encre md:min-h-9 pointer-coarse:min-h-11"
              >
                {element.libelle}
              </TabsPrimitive.Trigger>
            ))}
          </TabsPrimitive.List>

          <TabsPrimitive.Content
            value="roles"
            className="flex animate-page flex-col gap-5 rounded-md data-[state=inactive]:hidden"
          >
            {etatRoles.phase === "inactif" ||
            etatRoles.phase === "chargement" ? (
              <SkeletonTable
                rows={3}
                columns={2}
                label="Chargement des rôles du membre…"
              />
            ) : null}

            {etatRoles.phase === "interdit" ? (
              <AccesRefuse>
                Vous n&apos;avez pas la permission requise pour consulter les
                rôles de ce membre.
              </AccesRefuse>
            ) : null}

            {etatRoles.phase === "panne" ? (
              <ErrorState
                description="Le chargement des rôles du membre n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
                requestId={etatRoles.requestId}
                onRetry={() => {
                  void chargerRoles();
                }}
              />
            ) : null}

            {etatRoles.phase === "pret" ? (
              <>
                <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
                  <Button
                    type="button"
                    disabled={enAction || utilisateur.status !== "active"}
                    onClick={() => {
                      setSucces(null);
                      setDialogueAttribution(true);
                    }}
                  >
                    <Plus aria-hidden="true" className="size-4.5" />
                    Attribuer un rôle
                  </Button>
                  {utilisateur.status !== "active" ? (
                    <p className="text-small text-texte-2">
                      Un rôle ne peut être attribué qu&apos;à un membre actif de
                      l&apos;établissement.
                    </p>
                  ) : null}
                </div>
                {etatRoles.donnees.is_owner ? (
                  <p className="max-w-texte text-small text-texte-2">
                    Ce membre est{" "}
                    <span className="font-semibold text-texte-1">
                      propriétaire
                    </span>{" "}
                    de l&apos;établissement : il détient l&apos;ensemble des
                    permissions, en plus des rôles attribués ci-dessous.
                  </p>
                ) : null}
                {etatRoles.donnees.roles.length === 0 ? (
                  <EmptyState
                    icon={Shield}
                    title="Aucun rôle attribué"
                    description={
                      etatRoles.donnees.is_owner
                        ? "Ce membre est propriétaire : il détient l'ensemble des permissions sans rôle attribué."
                        : "Ce membre ne détient aucun rôle attribué. Attribuez-lui un rôle pour lui donner les permissions nécessaires."
                    }
                  />
                ) : (
                  <ul
                    aria-label="Rôles attribués au membre"
                    className="flex flex-col divide-y divide-separateur"
                  >
                    {etatRoles.donnees.roles.map((role) => (
                      <li key={role.id}>
                        <LigneRoleAttribue
                          role={role}
                          desactive={enAction}
                          surRetrait={() => demanderRetraitRole(role)}
                        />
                      </li>
                    ))}
                  </ul>
                )}
                <p className="max-w-texte text-caption text-texte-2">
                  L&apos;attribution et le retrait d&apos;un rôle prennent effet
                  immédiatement, sans attendre l&apos;expiration du jeton du
                  membre. Chaque opération est enregistrée dans le journal
                  d&apos;audit avec l&apos;auteur, le rôle et la portée.
                </p>
              </>
            ) : null}
          </TabsPrimitive.Content>

          <TabsPrimitive.Content
            value="sessions"
            className="flex animate-page flex-col gap-5 rounded-md data-[state=inactive]:hidden"
          >
            {sessions.length === 0 ? (
              <EmptyState
                title="Aucune session active"
                description="Ce membre n'a aucune session active dans cet établissement."
              />
            ) : (
              <TableauAppareils
                legende="Sessions actives du membre"
                appareils={sessions}
                expiration
              />
            )}
            <div>
              <Button
                type="button"
                variant="secondary"
                disabled={enAction || sessions.length === 0}
                onClick={() => ouvrirDialogue("sessions")}
              >
                Révoquer toutes les sessions
              </Button>
            </div>
          </TabsPrimitive.Content>

          <TabsPrimitive.Content
            value="audit"
            className="flex max-w-texte animate-page flex-col items-start gap-4 rounded-md text-small text-texte-2 data-[state=inactive]:hidden"
          >
            <p>
              Consultez l&apos;historique complet des changements d&apos;accès
              concernant ce membre (attributions et retraits de rôle, rôle et
              portée, acteur, date) dans le journal d&apos;audit de
              l&apos;établissement.
            </p>
            <p>
              Les actions de gestion de ce compte (invitation, révocation de
              sessions, désactivation, archivage) sont enregistrées dans le
              journal d&apos;audit avec l&apos;adresse e-mail masquée, sans
              aucun jeton.
            </p>
            <Button
              type="button"
              variant="secondary"
              onClick={() =>
                naviguerVers(
                  `/administration/audit?cible=${encodeURIComponent(utilisateur.id)}`,
                )
              }
            >
              Consulter le journal d&apos;audit
            </Button>
          </TabsPrimitive.Content>
        </TabsPrimitive.Root>

        <aside aria-label="Accès au compte" className="flex flex-col gap-5">
          <h2 className="text-title font-semibold">Accès au compte</h2>
          <ListeDefinitions
            className="-mt-2 [&_dt]:md:w-32"
            elements={[
              {
                libelle: "Dernière connexion",
                valeur: utilisateur.last_login_at
                  ? momentLisible(utilisateur.last_login_at)
                  : "Jamais",
              },
              {
                libelle: "Membre depuis",
                valeur: utilisateur.joined_at
                  ? formatDate(utilisateur.joined_at)
                  : null,
              },
              {
                libelle: "Compte créé",
                valeur: momentLisible(utilisateur.created_at),
              },
            ]}
          />
          <div className="-ml-4.5 flex flex-col items-start gap-1">
            <Button
              type="button"
              variant="danger"
              disabled={enAction || !desactivationPossible}
              onClick={() => ouvrirDialogue("desactiver")}
            >
              <CircleSlash aria-hidden="true" className="size-4.5" />
              Désactiver le compte
            </Button>
            <Button
              type="button"
              variant="danger"
              disabled={enAction || !archivagePossible}
              onClick={() => ouvrirDialogue("archiver")}
            >
              <Archive aria-hidden="true" className="size-4.5" />
              Archiver le compte
            </Button>
          </div>
        </aside>
      </div>

      <ConfirmDialog
        open={dialogue === "desactiver"}
        onOpenChange={fermerDialogue}
        title="Désactiver ce compte"
        description={
          <>
            <p>
              Le membre <span className="font-medium">{utilisateur.email}</span>{" "}
              sera désactivé immédiatement : toutes ses sessions actives seront
              révoquées et il ne pourra plus accéder à l&apos;établissement.
            </p>
            <p>
              Son historique et le journal d&apos;audit sont conservés.
            </p>
          </>
        }
        confirmLabel="Désactiver le compte"
        loadingLabel="Désactivation…"
        variant="destructive"
        loading={enAction}
        error={erreurDialogue ?? undefined}
        onConfirm={() => {
          void confirmerTransition("desactiver");
        }}
      />

      <ConfirmDialog
        open={dialogue === "archiver"}
        onOpenChange={fermerDialogue}
        title="Archiver ce compte"
        description={
          <>
            <p>
              Le membre <span className="font-medium">{utilisateur.email}</span>{" "}
              sera archivé immédiatement : son accès est retiré et ses sessions
              actives sont révoquées.
            </p>
            <p>
              Sa fiche, son historique et le journal d&apos;audit sont
              conservés (aucune suppression physique). Un compte archivé ne
              peut plus être réactivé.
            </p>
          </>
        }
        confirmLabel="Archiver le compte"
        loadingLabel="Archivage…"
        variant="destructive"
        confirmationText={utilisateur.email}
        confirmationPlaceholder="Adresse e-mail du compte"
        loading={enAction}
        error={erreurDialogue ?? undefined}
        onConfirm={() => {
          void confirmerTransition("archiver");
        }}
      />

      <ConfirmDialog
        open={dialogue === "sessions"}
        onOpenChange={fermerDialogue}
        title="Révoquer toutes les sessions"
        description={
          <>
            <p>
              Toutes les sessions actives de{" "}
              <span className="font-medium">{utilisateur.email}</span> dans cet
              établissement seront révoquées immédiatement.
            </p>
            <p>L&apos;utilisateur devra se reconnecter pour accéder à son compte.</p>
          </>
        }
        confirmLabel="Révoquer les sessions"
        loadingLabel="Révocation…"
        variant="destructive"
        loading={enAction}
        error={erreurDialogue ?? undefined}
        onConfirm={() => {
          void confirmerRevocationSessions();
        }}
      />

      <ConfirmDialog
        open={roleARetirer !== null}
        onOpenChange={fermerRetraitRole}
        title="Retirer ce rôle"
        description={
          roleARetirer ? (
            <>
              <p>
                Le rôle{" "}
                <span className="font-medium">
                  {roleARetirer.role_name} ({roleARetirer.role_code})
                </span>{" "}
                attribué à{" "}
                <span className="font-medium">{utilisateur.email}</span> sera
                retiré immédiatement.
              </p>
              <p>
                Le retrait prend effet sans attendre l&apos;expiration du jeton
                du membre et est enregistré dans le journal d&apos;audit.
              </p>
            </>
          ) : (
            <p />
          )
        }
        confirmLabel="Retirer le rôle"
        loadingLabel="Retrait…"
        variant="destructive"
        loading={enAction}
        error={erreurDialogue ?? undefined}
        onConfirm={() => {
          void confirmerRetraitRole();
        }}
      />

      <DialogueAttributionRole
        open={dialogueAttribution}
        onOpenChange={(ouvert) => {
          if (!ouvert) setDialogueAttribution(false);
        }}
        utilisateur={utilisateur}
        roleInitial={roleInitial}
        onAttribution={surAttribution}
        onSessionExpiree={surSessionExpireeAttribution}
      />
    </>
  );
}
