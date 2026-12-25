"use client";

import * as React from "react";
import { Mail, Send, UserPlus } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { ErrorState } from "@/components/patterns/error-state";
import { FormField } from "@/components/patterns/form-field";
import { ListeDefinitions } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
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
import { AccesRefuse, SessionExpiree } from "@/features/compte/etats-acces";
import { useConfirmationRole } from "@/features/roles/confirmation";
import { DomainesDuRole } from "@/features/roles/droits-lisibles";
import { messageErreurUtilisateur } from "@/features/utilisateurs/messages-utilisateurs";

/**
 * Formulaire d'invitation d'un utilisateur (US-03-05, FR-IAM-001, UX-IAM-02).
 *
 * Une colonne : adresse e-mail, rôle (rôles système + rôles personnalisés
 * actifs de l'établissement), durée de validité, aperçu de l'invitation puis
 * envoi. La réponse est identique que l'adresse corresponde ou non à un compte
 * existant (non-énumération) et le jeton d'activation n'est jamais affiché :
 * le lien part uniquement par e-mail. Si l'e-mail n'a pas pu être envoyé,
 * l'invitation reste enregistrée et l'écran l'indique clairement. Un rôle
 * sensible demande de confirmer son identité ; l'envoi reprend ensuite seul.
 */

type OptionRole = {
  code: string;
  name: string;
  description: string;
  portee: string;
  permissions: string[];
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
    permissions: role.permissions,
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
        permissions: role.permissions,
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

/** Ce que l'invitation attend encore. */
function EnAttente({ children }: { children: React.ReactNode }) {
  return <span className="font-normal text-texte-3">{children}</span>;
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
  const { confirmer, dialogue } = useConfirmationRole("user.invite");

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
      const reponse = await confirmer(() =>
        creerInvitation({
          email: email.trim(),
          role_code: codeRole,
          expires_in_hours: Number(duree),
        }),
      );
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
      <SkeletonTable
        rows={3}
        columns={1}
        label="Chargement des rôles disponibles…"
      />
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
      <AccesRefuse>
        Vous n&apos;avez pas la permission requise pour inviter des utilisateurs
        dans cet établissement.
      </AccesRefuse>
    );
  }

  if (etat.phase === "expiree") {
    return (
      <SessionExpiree>
        Connectez-vous à nouveau pour inviter des utilisateurs.
      </SessionExpiree>
    );
  }

  const { roles } = etat;

  if (resultat) {
    const { invitation, emailSent } = resultat;
    const role = roles.find(({ code }) => code === invitation.role_code);
    return (
      <section
        data-slot="invitation-enregistree"
        className="flex animate-page flex-col items-start gap-6"
      >
        <Alerte
          ton={emailSent ? "succes" : "attention"}
          titre="Invitation enregistrée"
        >
          {emailSent ? (
            <p>
              Un e-mail contenant le lien d&apos;activation a été envoyé à{" "}
              <span className="font-semibold text-texte-1">
                {invitation.email}
              </span>
              . Le lien est valable jusqu&apos;au{" "}
              {formatDate(invitation.expires_at)} à{" "}
              {formatTime(invitation.expires_at)} pour le rôle{" "}
              <span className="font-semibold text-texte-1">
                {role?.name ?? invitation.role_code}
              </span>
              .
            </p>
          ) : (
            <p role="alert">
              L&apos;invitation a été enregistrée pour {invitation.email}, mais
              l&apos;e-mail n&apos;a pas pu être envoyé. Vous pouvez réessayer
              en créant une nouvelle invitation pour cette adresse ; la
              précédente sera alors remplacée.
            </p>
          )}
        </Alerte>
        <p className="text-small text-texte-2">
          Le lien d&apos;activation n&apos;est jamais affiché ici : il est
          transmis uniquement par e-mail. Cette page ne révèle pas si
          l&apos;adresse correspond déjà à un compte.
        </p>
        <div className="flex flex-wrap gap-2">
          <Button
            type="button"
            onClick={() => naviguerVers("/administration/utilisateurs")}
          >
            Retour à la liste des utilisateurs
          </Button>
          <Button type="button" variant="secondary" onClick={reinitialiser}>
            <UserPlus aria-hidden="true" className="size-4.5" />
            Inviter un autre utilisateur
          </Button>
        </div>
      </section>
    );
  }

  const roleChoisi = roles.find((role) => role.code === codeRole) ?? null;
  const dureeChoisie =
    DUREES.find((option) => option.valeur === duree) ?? DUREES[1];

  return (
    <div className="flex flex-col gap-5">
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
                    {role.name}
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
          className="flex flex-col gap-2 rounded-xl bg-structure p-5"
        >
          <h2
            id="apercu-invitation-titre"
            className="flex items-center gap-2.5 text-headline font-semibold"
          >
            <Mail
              aria-hidden="true"
              strokeWidth={1.75}
              className="size-5 shrink-0"
            />
            Aperçu de l&apos;invitation
          </h2>
          <ListeDefinitions
            elements={[
              {
                libelle: "Destinataire",
                valeur: email.trim() || <EnAttente>À saisir</EnAttente>,
              },
              {
                libelle: "Rôle",
                valeur: roleChoisi?.name ?? <EnAttente>À choisir</EnAttente>,
              },
              ...(roleChoisi
                ? [
                    { libelle: "Portée", valeur: roleChoisi.portee },
                    {
                      libelle: "Ce qu'il ouvre",
                      valeur:
                        roleChoisi.permissions.length > 0 ? (
                          <DomainesDuRole
                            permissions={roleChoisi.permissions}
                            libelle={`Domaines ouverts par le rôle ${roleChoisi.name}`}
                          />
                        ) : (
                          "Aucune permission implicite."
                        ),
                    },
                  ]
                : []),
              { libelle: "Validité", valeur: dureeChoisie.libelle },
            ]}
          />
          <p className="text-caption text-texte-2">
            Par sécurité, cette page ne révèle jamais si l&apos;adresse
            correspond déjà à un compte : la réponse est identique dans tous
            les cas. Le lien d&apos;activation n&apos;est transmis que par
            e-mail.
          </p>
        </section>

        {erreurs.general ? (
          <Alerte ton="danger" titre={erreurs.general} />
        ) : null}

        <div className="flex flex-wrap gap-2">
          <Button
            type="submit"
            size="lg"
            loading={envoi}
            loadingText="Envoi de l'invitation…"
          >
            <Send aria-hidden="true" className="size-4.5" />
            Envoyer l&apos;invitation
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="lg"
            onClick={() => naviguerVers("/administration/utilisateurs")}
          >
            Retour à la liste des utilisateurs
          </Button>
        </div>
      </form>
      {dialogue}
    </div>
  );
}
