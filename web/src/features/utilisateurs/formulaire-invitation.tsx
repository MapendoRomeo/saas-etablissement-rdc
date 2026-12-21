"use client";

import * as React from "react";
import { CircleAlert, CircleCheck, Mail, UserPlus } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { FormField } from "@/components/patterns/form-field";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import {
  listerRolesPersonnalises,
  listerRolesSysteme,
} from "@/lib/api/roles";
import {
  creerInvitation,
  type InvitationCreee,
} from "@/lib/api/utilisateurs";
import { formatDate, formatTime } from "@/lib/format";
import { naviguerVers } from "@/lib/navigation";
import { messageErreurUtilisateur } from "@/features/utilisateurs/messages-utilisateurs";

/**
 * Formulaire d'invitation d'un utilisateur (US-03-05, FR-IAM-001, UX-IAM-02).
 *
 * Une colonne : adresse e-mail, rôle (rôles système + rôles personnalisés
 * actifs de l'établissement), durée de validité, aperçu de l'invitation puis
 * envoi. La réponse est identique que l'adresse corresponde ou non à un compte
 * existant (non-énumération) et le jeton d'activation n'est jamais affiché :
 * le lien part uniquement par e-mail. Si l'e-mail n'a pas pu être envoyé,
 * l'invitation reste enregistrée et l'écran l'indique clairement.
 */

type OptionRole = {
  code: string;
  name: string;
  description: string;
  portee: string;
};

type Etat =
  | { phase: "chargement" }
  | { phase: "pret"; roles: OptionRole[] }
  | { phase: "expiree" }
  | { phase: "interdit" }
  | { phase: "panne"; requestId?: string };

type Erreurs = {
  email?: string;
  role_code?: string;
  general?: string;
};

type Duree = "24" | "72" | "168";

const DUREES: Array<{ valeur: Duree; libelle: string }> = [
  { valeur: "24", libelle: "24 heures" },
  { valeur: "72", libelle: "72 heures (3 jours)" },
  { valeur: "168", libelle: "7 jours (168 heures)" },
];

type ResultatChargementRoles =
  | { ok: true; roles: OptionRole[] }
  | { ok: false; expiree: boolean; interdit: boolean; requestId?: string };

async function chargerRoles(): Promise<ResultatChargementRoles> {
  const systeme = await listerRolesSysteme();
  if (!systeme.ok) {
    return {
      ok: false,
      expiree: systeme.code === "SESSION_INVALID",
      interdit: systeme.code === "FORBIDDEN",
      requestId: systeme.requestId,
    };
  }
  const roles: OptionRole[] = systeme.donnees.map((role) => ({
    code: role.code,
    name: role.name,
    description: role.description,
    portee: role.secondary_only ? "Établissement (secondaire uniquement)" : "Établissement",
  }));
  // Les rôles personnalisés actifs complètent la liste ; un refus ou une
  // panne de ce catalogue secondaire ne bloque pas l'invitation par rôle
  // système (défense en profondeur : l'API valide le code de rôle de toute façon).
  const personnalises = await listerRolesPersonnalises();
  if (personnalises.ok) {
    for (const role of personnalises.donnees) {
      if (!role.active) continue;
      if (roles.some((existant) => existant.code === role.code)) continue;
      roles.push({
        code: role.code,
        name: role.name,
        description: role.description,
        portee: role.scope === "tenant" ? "Établissement" : "Portée restreinte",
      });
    }
  } else if (personnalises.code === "SESSION_INVALID") {
    return { ok: false, expiree: true, interdit: false };
  }
  return { ok: true, roles };
}

function emailValide(email: string): boolean {
  const valeur = email.trim();
  const index = valeur.indexOf("@");
  if (index <= 0 || index !== valeur.lastIndexOf("@")) return false;
  const domaine = valeur.slice(index + 1);
  return domaine.length > 0 && domaine.includes(".") && !/\s/.test(valeur);
}

export function FormulaireInvitation() {
  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const [email, setEmail] = React.useState("");
  const [codeRole, setCodeRole] = React.useState("");
  const [duree, setDuree] = React.useState<Duree>("72");
  const [erreurs, setErreurs] = React.useState<Erreurs>({});
  const [envoi, setEnvoi] = React.useState(false);
  const [resultat, setResultat] = React.useState<{
    invitation: InvitationCreee;
    emailSent: boolean;
  } | null>(null);
  const lanceRef = React.useRef(false);

  const charger = React.useCallback(async () => {
    setEtat({ phase: "chargement" });
    const resultatRoles = await chargerRoles();
    if (resultatRoles.ok) {
      setEtat({ phase: "pret", roles: resultatRoles.roles });
      return;
    }
    if (resultatRoles.expiree) {
      setEtat({ phase: "expiree" });
      return;
    }
    if (resultatRoles.interdit) {
      setEtat({ phase: "interdit" });
      return;
    }
    setEtat({ phase: "panne", requestId: resultatRoles.requestId });
  }, []);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void charger();
  }, [charger]);

  function reinitialiser() {
    setEmail("");
    setCodeRole("");
    setDuree("72");
    setErreurs({});
    setResultat(null);
  }

  async function soumettre(evenement: React.FormEvent<HTMLFormElement>) {
    evenement.preventDefault();
    if (envoi) return;
    const prochaines: Erreurs = {};
    if (email.trim() === "") {
      prochaines.email = "L'adresse e-mail est obligatoire.";
    } else if (!emailValide(email)) {
      prochaines.email = "Saisissez une adresse e-mail valide.";
    }
    if (codeRole === "") {
      prochaines.role_code = "Choisissez un rôle pour cette invitation.";
    }
    setErreurs(prochaines);
    if (Object.keys(prochaines).length > 0) return;

    setEnvoi(true);
    try {
      const reponse = await creerInvitation({
        email: email.trim(),
        role_code: codeRole,
        expires_in_hours: Number(duree),
      });
      if (reponse.ok) {
        setResultat({
          invitation: reponse.invitation,
          emailSent: reponse.emailSent,
        });
        return;
      }
      if (reponse.code === "SESSION_INVALID") {
        setEtat({ phase: "expiree" });
        return;
      }
      setErreurs({ general: messageErreurUtilisateur(reponse.code) });
    } finally {
      setEnvoi(false);
    }
  }

  if (etat.phase === "chargement") {
    return (
      <p role="status" className="text-small text-neutral-700">
        Chargement des rôles disponibles…
      </p>
    );
  }

  if (etat.phase === "panne") {
    return (
      <ErrorState
        description="Le chargement des rôles n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
        requestId={etat.requestId}
        onRetry={() => {
          void charger();
        }}
      />
    );
  }

  if (etat.phase === "interdit") {
    return (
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
            Vous n&apos;avez pas la permission requise pour inviter des
            utilisateurs dans cet établissement.
          </p>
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
              Connectez-vous à nouveau pour inviter des utilisateurs.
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

  if (resultat) {
    const { invitation, emailSent } = resultat;
    return (
      <section
        role="status"
        data-slot="invitation-enregistree"
        className="flex flex-col gap-4 rounded-md border border-success-600 bg-success-bg px-4 py-4"
      >
        <div className="flex items-start gap-3">
          <CircleCheck
            aria-hidden="true"
            className="mt-0.5 size-5 shrink-0 text-success-600"
          />
          <div className="flex flex-1 flex-col gap-2">
            <p className="text-small font-semibold text-neutral-950">
              Invitation enregistrée
            </p>
            {emailSent ? (
              <p className="text-small text-neutral-950">
                Un e-mail contenant le lien d&apos;activation a été envoyé à{" "}
                <span className="font-medium">{invitation.email}</span>. Le lien
                est valable jusqu&apos;au {formatDate(invitation.expires_at)} à{" "}
                {formatTime(invitation.expires_at)} pour le rôle{" "}
                <code>{invitation.role_code}</code>.
              </p>
            ) : (
              <p
                role="alert"
                className="flex items-start gap-2 rounded-md border border-warning-600 bg-warning-bg px-3 py-2 text-small text-warning-600"
              >
                <CircleAlert
                  aria-hidden="true"
                  className="mt-0.5 size-4 shrink-0"
                />
                <span>
                  L&apos;invitation a été enregistrée pour {invitation.email},
                  mais l&apos;e-mail n&apos;a pas pu être envoyé. Vous pouvez
                  réessayer en créant une nouvelle invitation pour cette
                  adresse ; la précédente sera alors remplacée.
                </span>
              </p>
            )}
            <p className="text-caption text-neutral-700">
              Le lien d&apos;activation n&apos;est jamais affiché ici : il est
              transmis uniquement par e-mail. Cette page ne révèle pas si
              l&apos;adresse correspond déjà à un compte.
            </p>
          </div>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            variant="secondary"
            onClick={reinitialiser}
          >
            <UserPlus aria-hidden="true" className="size-4" />
            Inviter un autre utilisateur
          </Button>
          <Button
            type="button"
            onClick={() => naviguerVers("/administration/utilisateurs")}
          >
            Retour à la liste des utilisateurs
          </Button>
        </div>
      </section>
    );
  }

  const { roles } = etat;
  const roleChoisi = roles.find((role) => role.code === codeRole) ?? null;
  const dureeChoisie =
    DUREES.find((option) => option.valeur === duree) ?? DUREES[1];

  return (
    <div className="flex flex-col gap-5">
      <div>
        <Button
          type="button"
          variant="secondary"
          onClick={() => naviguerVers("/administration/utilisateurs")}
        >
          Retour à la liste des utilisateurs
        </Button>
      </div>

      <form
        noValidate
        onSubmit={(evenement) => {
          void soumettre(evenement);
        }}
        className="flex flex-col gap-5"
      >
        <FormField
          id="invitation-email"
          label="Adresse e-mail"
          required
          error={erreurs.email}
          help="Le lien d'activation sera envoyé à cette adresse."
        >
          <Input
            type="email"
            value={email}
            onChange={(evenement) => {
              setEmail(evenement.target.value);
              setErreurs((precedent) => ({
                ...precedent,
                email: undefined,
                general: undefined,
              }));
            }}
            autoComplete="off"
            placeholder="prenom.nom@exemple.cd"
          />
        </FormField>

        <FormField
          id="invitation-role"
          label="Rôle"
          required
          error={erreurs.role_code}
          help="Rôle attribué lors de l'acceptation de l'invitation."
        >
          {(controlProps) => (
            <Select
              value={codeRole === "" ? undefined : codeRole}
              onValueChange={(valeur) => {
                setCodeRole(valeur);
                setErreurs((precedent) => ({
                  ...precedent,
                  role_code: undefined,
                  general: undefined,
                }));
              }}
            >
              <SelectTrigger
                id={controlProps.id}
                aria-invalid={controlProps["aria-invalid"]}
                aria-describedby={controlProps["aria-describedby"]}
                aria-required={controlProps["aria-required"]}
              >
                <SelectValue placeholder="Choisir un rôle" />
              </SelectTrigger>
              <SelectContent>
                {roles.map((role) => (
                  <SelectItem key={role.code} value={role.code}>
                    {role.name} ({role.code})
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        </FormField>

        <FormField
          id="invitation-duree"
          label="Durée de validité du lien"
          help="Passé ce délai, l'invitation expire et doit être renouvelée."
        >
          {(controlProps) => (
            <Select
              value={duree}
              onValueChange={(valeur) => setDuree(valeur as Duree)}
            >
              <SelectTrigger
                id={controlProps.id}
                aria-invalid={controlProps["aria-invalid"]}
                aria-describedby={controlProps["aria-describedby"]}
              >
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {DUREES.map((option) => (
                  <SelectItem key={option.valeur} value={option.valeur}>
                    {option.libelle}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
        </FormField>

        <section
          aria-labelledby="apercu-invitation-titre"
          className="flex flex-col gap-2 rounded-md border border-neutral-200 bg-neutral-50 p-4"
        >
          <h2
            id="apercu-invitation-titre"
            className="flex items-center gap-2 text-body font-semibold text-neutral-950"
          >
            <Mail aria-hidden="true" className="size-5 shrink-0" />
            Aperçu de l&apos;invitation
          </h2>
          <dl className="flex flex-col gap-1 text-caption text-neutral-700">
            <div className="flex flex-wrap gap-1">
              <dt className="font-medium text-neutral-950">Destinataire :</dt>
              <dd className="break-words">{email.trim() || "—"}</dd>
            </div>
            <div className="flex flex-wrap gap-1">
              <dt className="font-medium text-neutral-950">Rôle :</dt>
              <dd>
                {roleChoisi
                  ? `${roleChoisi.name} (${roleChoisi.code})`
                  : "—"}
              </dd>
            </div>
            <div className="flex flex-wrap gap-1">
              <dt className="font-medium text-neutral-950">Portée :</dt>
              <dd>{roleChoisi ? roleChoisi.portee : "—"}</dd>
            </div>
            <div className="flex flex-wrap gap-1">
              <dt className="font-medium text-neutral-950">Validité :</dt>
              <dd>{dureeChoisie.libelle}</dd>
            </div>
          </dl>
          <p className="text-caption text-neutral-700">
            Par sécurité, cette page ne révèle jamais si l&apos;adresse
            correspond déjà à un compte : la réponse est identique dans tous
            les cas. Le lien d&apos;activation n&apos;est transmis que par
            e-mail.
          </p>
        </section>

        {erreurs.general ? (
          <p
            role="alert"
            className="flex items-start gap-2 rounded-md border border-danger-600 bg-danger-bg px-3 py-2 text-small text-danger-600"
          >
            <CircleAlert
              aria-hidden="true"
              className="mt-0.5 size-4 shrink-0"
            />
            <span>{erreurs.general}</span>
          </p>
        ) : null}

        <div className="flex justify-end">
          <Button
            type="submit"
            loading={envoi}
            loadingText="Envoi de l'invitation…"
          >
            <UserPlus aria-hidden="true" className="size-4" />
            Envoyer l&apos;invitation
          </Button>
        </div>
      </form>
    </div>
  );
}
