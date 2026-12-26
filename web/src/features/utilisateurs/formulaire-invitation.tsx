"use client";

import * as React from "react";
import { Mail, Plus, Send, UserMinus, UserPlus } from "lucide-react";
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
  creerInvitation,
  type InvitationCreee,
} from "@/lib/api/utilisateurs";
import { formatDate, formatTime } from "@/lib/format";
import { naviguerVers } from "@/lib/navigation";
import { AccesRefuse, SessionExpiree } from "@/features/compte/etats-acces";
import { ChoixRole } from "@/features/roles/choix-role";
import { PorteeNommee } from "@/features/roles/cibles";
import { useConfirmationRole } from "@/features/roles/confirmation";
import { DomainesDuRole } from "@/features/roles/droits-lisibles";
import {
  chargerOptionsRole,
  type OptionRole,
} from "@/features/roles/options-role";
import {
  ChampPortee,
  ciblesDe,
  erreurPortee,
  usePorteeProposee,
  type SaisiePortee,
} from "@/features/roles/portee-role";
import { aUnEffet } from "@/features/roles/permissions-lisibles";
import { MarqueSecondFacteur } from "@/features/roles/second-facteur-impose";
import { messageErreurUtilisateur } from "@/features/utilisateurs/messages-utilisateurs";

/**
 * Formulaire d'invitation d'un utilisateur (US-03-05, FR-IAM-001, UX-IAM-02).
 *
 * Une colonne : adresse e-mail, nom facultatif, un ou plusieurs rôles (rôles
 * système + rôles personnalisés actifs de l'établissement) avec l'endroit où
 * chacun vaut, durée de validité, aperçu de l'invitation puis envoi. La réponse est identique que l'adresse corresponde ou non à un compte
 * existant (non-énumération) et le jeton d'activation n'est jamais affiché :
 * le lien part uniquement par e-mail. Si l'e-mail n'a pas pu être envoyé,
 * l'invitation reste enregistrée et l'écran l'indique clairement. Un rôle
 * sensible demande de confirmer son identité ; l'envoi reprend ensuite seul.
 */

type Etat =
  | { phase: "chargement" }
  | { phase: "pret"; roles: OptionRole[] }
  | { phase: "expiree" }
  | { phase: "interdit" }
  | { phase: "panne"; requestId?: string };

type Erreurs = {
  email?: string;
  /** Par ligne de rôle. */
  roles?: { role?: string; portee?: string }[];
  general?: string;
};

type LigneRole = {
  /** Clé du rôle choisi, vide si aucun. */
  cle: string;
  /** Vide tant que la portée proposée n'a pas été touchée. */
  portee: SaisiePortee | null;
};

const LIGNE_VIDE: LigneRole = { cle: "", portee: null };
const ROLES_MAX = 5;
const NOM_MAX = 200;

type Duree = "24" | "72" | "168";

const DUREES: Array<{ valeur: Duree; libelle: string }> = [
  { valeur: "24", libelle: "24 heures" },
  { valeur: "72", libelle: "72 heures (3 jours)" },
  { valeur: "168", libelle: "7 jours (168 heures)" },
];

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
  const [nom, setNom] = React.useState("");
  const [lignes, setLignes] = React.useState<LigneRole[]>([LIGNE_VIDE]);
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
    const chargees = await chargerOptionsRole();
    if (chargees.ok) setEtat({ phase: "pret", roles: chargees.options });
    else if (chargees.code === "SESSION_INVALID") setEtat({ phase: "expiree" });
    else if (chargees.code === "FORBIDDEN") setEtat({ phase: "interdit" });
    else setEtat({ phase: "panne", requestId: chargees.requestId });
  }, []);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void charger();
  }, [charger]);

  const options = etat.phase === "pret" ? etat.roles : [];
  const choisis = lignes.map(
    ({ cle }) => options.find((option) => option.cle === cle) ?? null,
  );
  const proposer = usePorteeProposee(choisis);
  const portees = lignes.map(
    ({ portee }, rang) => portee ?? proposer(choisis[rang] ?? null),
  );

  function changerLigne(rang: number, ligne: LigneRole) {
    setLignes((avant) =>
      avant.map((autre, place) => (place === rang ? ligne : autre)),
    );
    setErreurs(({ email: surEmail }) => ({ email: surEmail }));
  }

  function reinitialiser() {
    setEmail("");
    setNom("");
    setLignes([LIGNE_VIDE]);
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
    const parLigne = choisis.map((role, rang) =>
      role
        ? { portee: erreurPortee(portees[rang]!) }
        : { role: "Choisissez un rôle pour cette invitation." },
    );
    if (parLigne.some((ligne) => ligne.role ?? ligne.portee)) {
      prochaines.roles = parLigne;
    }
    setErreurs(prochaines);
    if (Object.keys(prochaines).length > 0) return;

    setEnvoi(true);
    try {
      const reponse = await confirmer(() =>
        creerInvitation({
          email: email.trim(),
          ...(nom.trim() ? { person_name: nom.trim() } : {}),
          roles: choisis.flatMap((role, rang) =>
            role
              ? [{ role_code: role.code, scopes: ciblesDe(role, portees[rang]!) }]
              : [],
          ),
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

  if (resultat) {
    const { invitation, emailSent } = resultat;
    const noms = choisis.flatMap((role) => role?.name ?? []);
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
              {formatTime(invitation.expires_at)} pour{" "}
              {noms.length > 1 ? "les rôles" : "le rôle"}{" "}
              <span className="font-semibold text-texte-1">
                {noms.join(", ") || invitation.role_code}
              </span>
              .
            </p>
          ) : (
            <p role="alert">
              L&apos;invitation a été enregistrée pour {invitation.email}, mais
              l&apos;e-mail n&apos;a pas pu être envoyé. Renvoyez-la depuis la
              liste des utilisateurs.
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

  const secondFacteur = choisis.some((role) => role?.secondFacteur);
  const ouverts = [
    ...new Set(choisis.flatMap((role) => role?.permissions ?? [])),
  ].filter(aUnEffet);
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
          id="invitation-nom"
          label="Nom de la personne"
          optional
          help="Il la salue dans l'e-mail et la nomme dans vos listes."
        >
          <Input
            value={nom}
            maxLength={NOM_MAX}
            onChange={(evenement) => setNom(evenement.target.value)}
            autoComplete="off"
          />
        </FormField>

        {lignes.map((ligne, rang) => {
          const role = choisis[rang] ?? null;
          const suffixe = rang === 0 ? "" : `-${rang + 1}`;
          return (
            <div key={rang} className="flex flex-col gap-4">
              <FormField
                id={`invitation-role${suffixe}`}
                label={lignes.length > 1 ? `Rôle ${rang + 1}` : "Rôle"}
                required
                error={erreurs.roles?.[rang]?.role}
                help="Attribué quand la personne accepte l'invitation."
              >
                {(controlProps) => (
                  <ChoixRole
                    {...controlProps}
                    options={options}
                    valeur={ligne.cle}
                    dejaChoisis={lignes.flatMap(({ cle }, place) =>
                      place === rang ? [] : cle,
                    )}
                    surChangement={(cle) =>
                      changerLigne(rang, { cle, portee: null })
                    }
                  />
                )}
              </FormField>
              {role ? (
                <ChampPortee
                  id={`invitation-portee${suffixe}`}
                  role={role}
                  valeur={portees[rang]!}
                  surChangement={(portee) =>
                    changerLigne(rang, { ...ligne, portee })
                  }
                  erreur={erreurs.roles?.[rang]?.portee}
                />
              ) : null}
              {lignes.length > 1 ? (
                <Button
                  type="button"
                  variant="ghost"
                  size="sm"
                  className="-ml-3 self-start"
                  onClick={() => {
                    setLignes((avant) =>
                      avant.filter((_, place) => place !== rang),
                    );
                    setErreurs({});
                  }}
                >
                  <UserMinus aria-hidden="true" className="size-4" />
                  Enlever ce rôle
                </Button>
              ) : null}
            </div>
          );
        })}
        {lignes.length < ROLES_MAX && choisis.every(Boolean) ? (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="-mt-2 -ml-3 self-start"
            onClick={() => setLignes((avant) => [...avant, LIGNE_VIDE])}
          >
            <Plus aria-hidden="true" className="size-4" />
            Ajouter un autre rôle
          </Button>
        ) : null}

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
                valeur: choisis.some(Boolean) ? (
                  <ul className="flex flex-col gap-1">
                    {choisis.map((role, rang) =>
                      role ? (
                        <li key={role.cle}>
                          {role.name} :{" "}
                          {erreurPortee(portees[rang]!) ? (
                            <EnAttente>portée à choisir</EnAttente>
                          ) : (
                            <PorteeNommee
                              scopes={ciblesDe(role, portees[rang]!)}
                            />
                          )}
                        </li>
                      ) : null,
                    )}
                  </ul>
                ) : (
                  <EnAttente>À choisir</EnAttente>
                ),
              },
              ...(secondFacteur
                ? [
                    {
                      libelle: "À la connexion",
                      valeur: <MarqueSecondFacteur />,
                    },
                  ]
                : []),
              ...(choisis.some(Boolean)
                ? [
                    {
                      libelle: "Ce qu'il ouvre",
                      valeur:
                        ouverts.length > 0 ? (
                          <DomainesDuRole
                            permissions={ouverts}
                            libelle="Domaines ouverts par cette invitation"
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
