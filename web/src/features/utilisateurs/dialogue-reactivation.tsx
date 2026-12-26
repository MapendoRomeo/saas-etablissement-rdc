"use client";

import * as React from "react";
import { CircleAlert, CircleSlash, ShieldCheck } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { PorteeNommee } from "@/features/roles/cibles";
import { useConfirmationRole } from "@/features/roles/confirmation";
import { messageErreurReactivation } from "@/features/utilisateurs/messages-utilisateurs";
import {
  listerRolesUtilisateur,
  reactiverUtilisateur,
  type RoleAttribution,
  type Utilisateur,
} from "@/lib/api/utilisateurs";

/**
 * Rouvrir un compte désactivé ou archivé (FR-IAM-001, UX-IAM-03). Les rôles d'avant sont
 * montrés ; seuls ceux qui restent cochés reviennent, les autres sont retirés. Être
 * propriétaire ne revient que si on le coche. Un rôle sensible demande de confirmer son
 * identité.
 */

type Etat =
  | { phase: "chargement" }
  | { phase: "pret"; roles: RoleAttribution[]; proprietaire: boolean }
  | { phase: "panne"; requestId?: string };

function Ligne({
  id,
  coche,
  surChangement,
  desactivee = false,
  children,
}: {
  id: string;
  coche: boolean;
  surChangement: (coche: boolean) => void;
  desactivee?: boolean;
  children: React.ReactNode;
}) {
  return (
    <li className="flex items-start gap-3">
      <Checkbox
        id={id}
        checked={coche}
        disabled={desactivee}
        onCheckedChange={(valeur) => surChangement(valeur === true)}
      />
      <label
        htmlFor={id}
        className="flex min-w-0 cursor-pointer flex-col text-small text-texte-2 has-disabled:cursor-default"
      >
        {children}
      </label>
    </li>
  );
}

export function DialogueReactivation({
  utilisateur,
  surFermeture,
  surReouverture,
  surSessionExpiree,
}: {
  utilisateur: Utilisateur;
  surFermeture: () => void;
  surReouverture: (utilisateur: Utilisateur, rolesRetires: string[]) => void;
  surSessionExpiree: () => void;
}) {
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const [gardes, setGardes] = React.useState<ReadonlySet<string>>(new Set());
  const [proprietaire, setProprietaire] = React.useState(false);
  const [erreur, setErreur] = React.useState<string>();
  const [envoi, setEnvoi] = React.useState(false);
  const lanceRef = React.useRef(false);
  const { confirmer, dialogue } = useConfirmationRole("user.reactivate");
  const nom = utilisateur.display_name ?? utilisateur.email;

  const charger = React.useCallback(async () => {
    setEtat({ phase: "chargement" });
    const resultat = await listerRolesUtilisateur(utilisateur.id);
    if (resultat.ok) {
      const { roles, is_owner } = resultat.rolesMembre;
      setGardes(
        new Set(roles.filter(({ active }) => active).map(({ id }) => id)),
      );
      setEtat({ phase: "pret", roles, proprietaire: is_owner });
    } else if (resultat.code === "SESSION_INVALID") surSessionExpiree();
    else setEtat({ phase: "panne", requestId: resultat.requestId });
  }, [surSessionExpiree, utilisateur.id]);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void charger();
  }, [charger]);

  async function rouvrir() {
    if (envoi) return;
    setEnvoi(true);
    setErreur(undefined);
    const resultat = await confirmer(() =>
      reactiverUtilisateur(utilisateur.id, {
        assignment_ids: [...gardes],
        owner: proprietaire,
      }),
    );
    setEnvoi(false);
    if (resultat.ok) {
      surReouverture(resultat.utilisateur, resultat.rolesRetires);
    } else if (resultat.code === "SESSION_INVALID") surSessionExpiree();
    else setErreur(messageErreurReactivation(resultat.code));
  }

  return (
    <Dialog
      open
      onOpenChange={(ouvert) => {
        if (!ouvert && !envoi) surFermeture();
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Rouvrir ce compte</DialogTitle>
          <DialogDescription>
            <span className="font-medium text-texte-1">{nom}</span> pourra se
            reconnecter avec son mot de passe. Gardez les rôles qui doivent
            revenir ; les autres sont retirés.
          </DialogDescription>
        </DialogHeader>

        {etat.phase === "chargement" ? (
          <SkeletonTable
            rows={2}
            columns={1}
            label="Chargement des rôles d'avant…"
          />
        ) : null}
        {etat.phase === "panne" ? (
          <ErrorState
            description="Les rôles de cette personne n'ont pas pu être lus."
            requestId={etat.requestId}
            onRetry={() => {
              void charger();
            }}
          />
        ) : null}
        {etat.phase === "pret" ? (
          etat.roles.length === 0 && !etat.proprietaire ? (
            <p className="text-small text-texte-2">
              Cette personne n&apos;avait aucun rôle. Donnez-lui-en un après la
              réouverture.
            </p>
          ) : (
            <ul
              aria-label="Rôles d'avant"
              className="flex flex-col gap-3 rounded-xl bg-structure p-5"
            >
              {etat.proprietaire ? (
                <Ligne
                  id="rouvrir-proprietaire"
                  coche={proprietaire}
                  surChangement={setProprietaire}
                >
                  <Statut ton="info" icone={ShieldCheck}>
                    Propriétaire
                  </Statut>
                  <span>Tous les droits sur l&apos;école lui reviennent.</span>
                </Ligne>
              ) : null}
              {etat.roles.map((role) => (
                <Ligne
                  key={role.id}
                  id={`rouvrir-${role.id}`}
                  coche={gardes.has(role.id)}
                  desactivee={!role.active}
                  surChangement={(coche) =>
                    setGardes((avant) => {
                      const apres = new Set(avant);
                      if (coche) apres.add(role.id);
                      else apres.delete(role.id);
                      return apres;
                    })
                  }
                >
                  <span className="font-medium text-texte-1">
                    {role.role_name}
                  </span>
                  <span>
                    <PorteeNommee scopes={role.scopes} />
                  </span>
                  {role.active ? null : (
                    <Statut ton="neutral" icone={CircleSlash}>
                      Rôle désactivé : il ne revient pas
                    </Statut>
                  )}
                </Ligne>
              ))}
            </ul>
          )
        ) : null}

        {erreur ? (
          <p
            role="alert"
            className="flex items-start gap-2 rounded-md bg-danger-fond px-3 py-2 text-small text-danger"
          >
            <CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
            <span>{erreur}</span>
          </p>
        ) : null}

        <DialogFooter>
          <Button
            type="button"
            variant="secondary"
            disabled={envoi}
            onClick={surFermeture}
          >
            Annuler
          </Button>
          <Button
            type="button"
            disabled={etat.phase !== "pret"}
            loading={envoi}
            loadingText="Réouverture…"
            onClick={() => {
              void rouvrir();
            }}
          >
            Rouvrir le compte
          </Button>
        </DialogFooter>
        {dialogue}
      </DialogContent>
    </Dialog>
  );
}
