"use client";

import * as React from "react";
import { CircleAlert, UserPlus } from "lucide-react";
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
import { ChoixRole } from "@/features/roles/choix-role";
import { PorteeNommee } from "@/features/roles/cibles";
import { useConfirmationRole } from "@/features/roles/confirmation";
import {
  chargerOptionsRole,
  type OptionRole,
} from "@/features/roles/options-role";
import {
  ChampPortee,
  ciblesDe,
  erreurPortee,
  saisieDepuis,
  usePorteeProposee,
  type SaisiePortee,
} from "@/features/roles/portee-role";
import { AvisSecondFacteur } from "@/features/roles/second-facteur-impose";
import { messageErreurAttributionRole } from "@/features/utilisateurs/messages-utilisateurs";
import {
  attribuerRoleUtilisateur,
  changerPorteeRole,
  type RoleAttribution,
  type Utilisateur,
} from "@/lib/api/utilisateurs";

/**
 * Attribuer un rôle, ou changer où vaut un rôle déjà attribué (US-03-06, FR-IAM-003,
 * FR-IAM-007, FR-IAM-008, FR-IAM-009, UX-IAM-06).
 *
 * Le catalogue propose les rôles système et les rôles personnalisés actifs ; un rôle que
 * l'école ne peut pas donner reste visible, avec sa raison. La portée est toute l'école
 * ou autant de cibles qu'il faut, choisies par leur nom ; pour un rôle personnalisé
 * limité, seules ses propres cibles se cochent. Changer la portée ne retire pas le rôle :
 * la personne garde ses droits sans interruption. L'API reste seule juge de
 * l'anti-escalade, de l'applicabilité et des doublons ; ses codes sont traduits ici. Un
 * rôle sensible demande de confirmer son identité ; le geste reprend ensuite seul.
 */

type EtatCatalogue =
  | { phase: "chargement" }
  | { phase: "pret"; options: OptionRole[] }
  | { phase: "interdit" }
  | { phase: "panne"; requestId?: string };

type Erreurs = {
  role?: string;
  portee?: string;
  general?: string;
};

export type DialogueAttributionRoleProps = {
  open: boolean;
  onOpenChange: (ouvert: boolean) => void;
  utilisateur: Utilisateur;
  /** Attribution dont on change la portée ; absente pour en faire une nouvelle. */
  attribution?: RoleAttribution | null;
  /** Code de rôle présélectionné depuis `?role=…` (UX-IAM-06). */
  roleInitial?: string;
  onAttribution: (attribution: RoleAttribution) => void;
  onSessionExpiree: () => void;
};

export function DialogueAttributionRole({
  open,
  onOpenChange,
  ...formulaire
}: DialogueAttributionRoleProps) {
  const { utilisateur, attribution } = formulaire;
  const personne = (
    <span className="font-medium text-texte-1">
      {utilisateur.display_name ?? utilisateur.email}
    </span>
  );
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>
            {attribution ? "Changer la portée" : "Attribuer un rôle"}
          </DialogTitle>
          <DialogDescription>
            {attribution ? (
              <>
                {personne} garde le rôle {attribution.role_name}. Choisissez où il
                vaut désormais.
              </>
            ) : (
              <>
                Choisissez le rôle de {personne} et où il vaut. L&apos;effet est
                immédiat et reste au journal d&apos;audit.
              </>
            )}
          </DialogDescription>
        </DialogHeader>
        <FormulaireAttribution
          {...formulaire}
          onAnnuler={() => onOpenChange(false)}
        />
      </DialogContent>
    </Dialog>
  );
}

function FormulaireAttribution({
  utilisateur,
  attribution,
  roleInitial,
  onAttribution,
  onSessionExpiree,
  onAnnuler,
}: Omit<DialogueAttributionRoleProps, "open" | "onOpenChange"> & {
  onAnnuler: () => void;
}) {
  const [etatCatalogue, setEtatCatalogue] = React.useState<EtatCatalogue>({
    phase: "chargement",
  });
  const [cleRole, setCleRole] = React.useState("");
  // Vide tant que la proposition n'a pas été touchée.
  const [portee, setPortee] = React.useState<SaisiePortee | null>(
    attribution ? saisieDepuis(attribution.scopes) : null,
  );
  const [erreurs, setErreurs] = React.useState<Erreurs>({});
  const [envoi, setEnvoi] = React.useState(false);
  const lanceRef = React.useRef(false);
  const { confirmer, dialogue } = useConfirmationRole("role.assign");

  const enChangement = Boolean(attribution);
  const codeCherche = attribution?.role_code ?? roleInitial?.trim() ?? "";
  const chargerCatalogue = React.useCallback(async () => {
    setEtatCatalogue({ phase: "chargement" });
    const resultat = await chargerOptionsRole();
    if (!resultat.ok) {
      if (resultat.code === "SESSION_INVALID") {
        onSessionExpiree();
        return;
      }
      setEtatCatalogue(
        resultat.code === "FORBIDDEN"
          ? { phase: "interdit" }
          : { phase: "panne", requestId: resultat.requestId },
      );
      return;
    }
    const { options } = resultat;
    setEtatCatalogue({ phase: "pret", options });
    const cherche = options.find(({ code }) => code === codeCherche);
    if (cherche && (enChangement || !cherche.indisponible)) {
      setCleRole(cherche.cle);
    }
  }, [codeCherche, enChangement, onSessionExpiree]);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void chargerCatalogue();
  }, [chargerCatalogue]);

  const options = etatCatalogue.phase === "pret" ? etatCatalogue.options : [];
  const role = options.find(({ cle }) => cle === cleRole) ?? null;
  const proposer = usePorteeProposee([role]);
  const saisie = portee ?? proposer(role);

  async function soumettre(evenement: React.FormEvent<HTMLFormElement>) {
    evenement.preventDefault();
    if (envoi) return;
    const prochaines: Erreurs = role
      ? { portee: erreurPortee(saisie) }
      : { role: "Choisissez un rôle à attribuer." };
    setErreurs(prochaines);
    if (!role || prochaines.portee) return;

    const scopes = ciblesDe(role, saisie);
    setEnvoi(true);
    try {
      const resultat = await confirmer(() =>
        attribution
          ? changerPorteeRole(utilisateur.id, attribution.id, {
              scopes,
              version: attribution.version ?? 0,
            })
          : attribuerRoleUtilisateur(
              utilisateur.id,
              role.customRoleId
                ? { custom_role_id: role.customRoleId, scopes }
                : { role_code: role.code, scopes },
            ),
      );
      if (resultat.ok) {
        onAttribution(resultat.attribution);
        return;
      }
      if (resultat.code === "SESSION_INVALID") {
        onSessionExpiree();
        return;
      }
      setErreurs({ general: messageErreurAttributionRole(resultat.code) });
    } finally {
      setEnvoi(false);
    }
  }

  if (etatCatalogue.phase === "chargement") {
    return (
      <p role="status" className="text-small text-texte-2">
        Chargement des rôles disponibles…
      </p>
    );
  }

  if (etatCatalogue.phase === "interdit") {
    return (
      <div className="flex flex-col gap-4">
        <div
          role="alert"
          data-slot="acces-refuse"
          className="flex items-start gap-3 rounded-md bg-danger-fond px-4 py-4"
        >
          <CircleAlert
            aria-hidden="true"
            className="mt-0.5 size-5 shrink-0 text-danger"
          />
          <div className="flex flex-1 flex-col gap-1">
            <p className="text-small font-semibold text-texte-1">
              Accès non autorisé
            </p>
            <p className="text-small text-texte-2">
              Vous n&apos;avez pas la permission requise pour attribuer des
              rôles dans cet établissement.
            </p>
          </div>
        </div>
        <DialogFooter>
          <Button type="button" variant="secondary" onClick={onAnnuler}>
            Fermer
          </Button>
        </DialogFooter>
      </div>
    );
  }

  if (etatCatalogue.phase === "panne") {
    return (
      <ErrorState
        description="Le chargement des rôles n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
        requestId={etatCatalogue.requestId}
        onRetry={() => {
          void chargerCatalogue();
        }}
      />
    );
  }

  if (attribution && !role) {
    return (
      <div className="flex flex-col gap-4">
        <p role="alert" className="text-small text-texte-2">
          Ce rôle n&apos;est plus dans la liste de votre établissement : sa
          portée ne peut plus changer. Vous pouvez encore le retirer.
        </p>
        <DialogFooter>
          <Button type="button" variant="secondary" onClick={onAnnuler}>
            Fermer
          </Button>
        </DialogFooter>
      </div>
    );
  }

  return (
    <>
      <form
        noValidate
        onSubmit={(evenement) => {
          void soumettre(evenement);
        }}
        className="flex flex-col gap-4"
      >
        {attribution ? null : (
          <FormField
            id="attribution-role"
            label="Rôle"
            required
            error={erreurs.role}
            help="Rôles système et rôles personnalisés actifs de l'établissement."
          >
            {(controlProps) => (
              <ChoixRole
                {...controlProps}
                options={options}
                valeur={cleRole}
                surChangement={(cle) => {
                  setCleRole(cle);
                  setPortee(null);
                  setErreurs({});
                }}
              />
            )}
          </FormField>
        )}

        {role ? (
          <section
            aria-label="Portée du rôle"
            className="flex flex-col gap-4 rounded-xl bg-structure p-5"
          >
            <p className="text-small text-texte-2">{role.description}</p>
            {role.secondFacteur && !attribution ? <AvisSecondFacteur /> : null}
            <ChampPortee
              id="attribution-portee"
              role={role}
              valeur={saisie}
              surChangement={(suivante) => {
                setPortee(suivante);
                setErreurs({});
              }}
              erreur={erreurs.portee}
            />
            {erreurPortee(saisie) ? null : (
              <p
                data-slot="portee-choisie"
                className="text-small text-texte-2"
              >
                <span className="font-medium text-texte-1">{role.name}</span> :{" "}
                <PorteeNommee scopes={ciblesDe(role, saisie)} />
              </p>
            )}
          </section>
        ) : null}

        {erreurs.general ? (
          <p
            role="alert"
            className="flex items-start gap-2 rounded-md bg-danger-fond px-3 py-2 text-small text-danger"
          >
            <CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
            <span>{erreurs.general}</span>
          </p>
        ) : null}

        <DialogFooter>
          <Button
            type="button"
            variant="secondary"
            onClick={onAnnuler}
            disabled={envoi}
          >
            Annuler
          </Button>
          <Button type="submit" loading={envoi} loadingText="Enregistrement…">
            {attribution ? null : (
              <UserPlus aria-hidden="true" className="size-4" />
            )}
            {attribution ? "Enregistrer la portée" : "Attribuer le rôle"}
          </Button>
        </DialogFooter>
      </form>
      {/* Hors du formulaire : confirmer son identité ne doit pas le soumettre. */}
      {dialogue}
    </>
  );
}
