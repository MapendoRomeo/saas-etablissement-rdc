"use client";

import * as React from "react";
import {
  Building2,
  CircleAlert,
  CircleCheck,
  Mail,
  UserPlus,
} from "lucide-react";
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
  creerTenant,
  type InvitationAdminInitial,
  type TenantProvisionne,
  type TypeEtablissement,
} from "@/lib/api/plateforme";
import { formatDate, formatTime } from "@/lib/format";
import { naviguerVers } from "@/lib/navigation";
import { messageErreurProvisionnement } from "@/features/plateforme/messages-plateforme";

/**
 * Formulaire de provisionnement d'un établissement et de son administrateur
 * initial (US-05-01, FR-SAAS-001..003, UX-PLAT-01).
 *
 * Une colonne : nom, type d'établissement, pays ISO alpha-2, domaine unique,
 * adresse de l'administrateur initial et durée de validité de l'invitation.
 * L'établissement est créé en état « En configuration ». Le jeton
 * d'invitation n'est jamais affiché : le lien d'activation part uniquement
 * par e-mail. Si l'e-mail n'a pas pu être envoyé, l'établissement reste créé
 * et l'écran l'indique clairement.
 */

type Etat = "formulaire" | "expiree" | "interdit";

type Erreurs = {
  name?: string;
  establishment_type?: string;
  country?: string;
  domain?: string;
  initial_admin_email?: string;
  general?: string;
};

type Duree = "24" | "72" | "168";

const DUREES: Array<{ valeur: Duree; libelle: string }> = [
  { valeur: "24", libelle: "24 heures" },
  { valeur: "72", libelle: "72 heures (3 jours)" },
  { valeur: "168", libelle: "7 jours (168 heures)" },
];

const TYPES: Array<{ valeur: TypeEtablissement; libelle: string }> = [
  { valeur: "maternelle", libelle: "Maternelle" },
  { valeur: "primaire", libelle: "Primaire" },
  { valeur: "secondaire", libelle: "Secondaire" },
  { valeur: "mixte", libelle: "Mixte" },
];

function emailValide(email: string): boolean {
  const valeur = email.trim();
  const index = valeur.indexOf("@");
  if (index <= 0 || index !== valeur.lastIndexOf("@")) return false;
  const domaine = valeur.slice(index + 1);
  return domaine.length > 0 && domaine.includes(".") && !/\s/.test(valeur);
}

function domaineValide(brut: string): boolean {
  const valeur = brut.trim().toLowerCase().replace(/\.$/, "");
  if (valeur.length < 4 || valeur.length > 253) return false;
  const labels = valeur.split(".");
  if (labels.length < 2) return false;
  return labels.every((label) => {
    if (label.length === 0 || label.length > 63) return false;
    if (!/^[a-z0-9-]+$/.test(label)) return false;
    return !label.startsWith("-") && !label.endsWith("-");
  }) && /^[a-z]{2,63}$/.test(labels[labels.length - 1]);
}

export function FormulaireProvisionnement() {
  const [etat, setEtat] = React.useState<Etat>("formulaire");
  const [nom, setNom] = React.useState("");
  const [type, setType] = React.useState("");
  const [pays, setPays] = React.useState("");
  const [domaine, setDomaine] = React.useState("");
  const [emailAdmin, setEmailAdmin] = React.useState("");
  const [duree, setDuree] = React.useState<Duree>("72");
  const [erreurs, setErreurs] = React.useState<Erreurs>({});
  const [envoi, setEnvoi] = React.useState(false);
  const [resultat, setResultat] = React.useState<{
    tenant: TenantProvisionne;
    invitation: InvitationAdminInitial;
    emailSent: boolean;
  } | null>(null);

  function reinitialiser() {
    setNom("");
    setType("");
    setPays("");
    setDomaine("");
    setEmailAdmin("");
    setDuree("72");
    setErreurs({});
    setResultat(null);
  }

  async function soumettre(evenement: React.FormEvent<HTMLFormElement>) {
    evenement.preventDefault();
    if (envoi) return;
    const prochaines: Erreurs = {};
    const nomNettoye = nom.trim();
    if (nomNettoye === "") {
      prochaines.name = "Le nom de l'établissement est obligatoire.";
    } else if (nomNettoye.length < 2 || nomNettoye.length > 200) {
      prochaines.name =
        "Le nom de l'établissement doit contenir entre 2 et 200 caractères.";
    }
    if (type === "") {
      prochaines.establishment_type =
        "Choisissez le type d'établissement.";
    }
    const paysNettoye = pays.trim().toUpperCase();
    if (paysNettoye === "") {
      prochaines.country = "Le pays est obligatoire.";
    } else if (!/^[A-Z]{2}$/.test(paysNettoye)) {
      prochaines.country =
        "Saisissez un code pays ISO à deux lettres (par exemple CD).";
    }
    const domaineNettoye = domaine.trim().toLowerCase().replace(/\.$/, "");
    if (domaineNettoye === "") {
      prochaines.domain = "Le domaine est obligatoire.";
    } else if (!domaineValide(domaineNettoye)) {
      prochaines.domain =
        "Saisissez un domaine valide et unique (par exemple ecole-exemple.cd).";
    }
    const emailNettoye = emailAdmin.trim().toLowerCase();
    if (emailNettoye === "") {
      prochaines.initial_admin_email =
        "L'adresse e-mail de l'administrateur initial est obligatoire.";
    } else if (!emailValide(emailNettoye)) {
      prochaines.initial_admin_email =
        "Saisissez une adresse e-mail valide.";
    }
    setErreurs(prochaines);
    if (Object.keys(prochaines).length > 0) return;

    setEnvoi(true);
    try {
      const reponse = await creerTenant({
        name: nomNettoye,
        establishment_type: type as TypeEtablissement,
        country: paysNettoye,
        domain: domaineNettoye,
        initial_admin_email: emailNettoye,
        expires_in_hours: Number(duree),
      });
      if (reponse.ok) {
        setResultat({
          tenant: reponse.tenant,
          invitation: reponse.invitation,
          emailSent: reponse.emailSent,
        });
        return;
      }
      if (reponse.code === "SESSION_INVALID") {
        setEtat("expiree");
        return;
      }
      if (reponse.code === "FORBIDDEN") {
        setEtat("interdit");
        return;
      }
      setErreurs({
        general: messageErreurProvisionnement(reponse.code),
      });
    } finally {
      setEnvoi(false);
    }
  }

  if (etat === "interdit") {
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
            Vous n&apos;avez pas la permission de plateforme requise pour créer
            un établissement.
          </p>
        </div>
      </div>
    );
  }

  if (etat === "expiree") {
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
              Connectez-vous à nouveau pour créer un établissement.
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
    const { tenant, invitation, emailSent } = resultat;
    return (
      <section
        role="status"
        data-slot="etablissement-provisionne"
        className="flex flex-col gap-4 rounded-md border border-success-600 bg-success-bg px-4 py-4"
      >
        <div className="flex items-start gap-3">
          <CircleCheck
            aria-hidden="true"
            className="mt-0.5 size-5 shrink-0 text-success-600"
          />
          <div className="flex flex-1 flex-col gap-2">
            <p className="text-small font-semibold text-neutral-950">
              Établissement créé en configuration
            </p>
            <p className="text-small text-neutral-950">
              <span className="font-medium">{tenant.name}</span> (code{" "}
              <code>{tenant.code}</code>, domaine{" "}
              <span className="font-medium">{tenant.domain}</span>) est en état
              « En configuration ».
            </p>
            {emailSent ? (
              <p className="text-small text-neutral-950">
                Une invitation expirant le {formatDate(invitation.expires_at)} à{" "}
                {formatTime(invitation.expires_at)} a été envoyée à{" "}
                <span className="font-medium">{invitation.email}</span> pour le
                rôle administrateur initial{" "}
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
                  L&apos;établissement et l&apos;invitation de{" "}
                  {invitation.email} ont été enregistrés, mais l&apos;e-mail
                  n&apos;a pas pu être envoyé. L&apos;administrateur initial
                  devra recevoir un nouveau lien d&apos;activation.
                </span>
              </p>
            )}
            <p className="text-caption text-neutral-700">
              Le lien d&apos;activation n&apos;est jamais affiché ici : il est
              transmis uniquement par e-mail. La création et l&apos;invitation
              sont auditées.
            </p>
          </div>
        </div>
        <div className="flex flex-wrap gap-2">
          <Button type="button" variant="secondary" onClick={reinitialiser}>
            <Building2 aria-hidden="true" className="size-4" />
            Créer un autre établissement
          </Button>
        </div>
      </section>
    );
  }

  const typeChoisi = TYPES.find((option) => option.valeur === type) ?? null;
  const dureeChoisie =
    DUREES.find((option) => option.valeur === duree) ?? DUREES[1];

  return (
    <form
      noValidate
      onSubmit={(evenement) => {
        void soumettre(evenement);
      }}
      className="flex flex-col gap-5"
    >
      <FormField
        id="provisionnement-nom"
        label="Nom de l'établissement"
        required
        error={erreurs.name}
        help="Nom affiché dans l'établissement et dans l'invitation."
      >
        <Input
          value={nom}
          onChange={(evenement) => {
            setNom(evenement.target.value);
            setErreurs((precedent) => ({
              ...precedent,
              name: undefined,
              general: undefined,
            }));
          }}
          autoComplete="off"
          placeholder="École Les Horizons"
        />
      </FormField>

      <FormField
        id="provisionnement-type"
        label="Type d'établissement"
        required
        error={erreurs.establishment_type}
      >
        {(controlProps) => (
          <Select
            value={type === "" ? undefined : type}
            onValueChange={(valeur) => {
              setType(valeur);
              setErreurs((precedent) => ({
                ...precedent,
                establishment_type: undefined,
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
              <SelectValue placeholder="Choisir un type" />
            </SelectTrigger>
            <SelectContent>
              {TYPES.map((option) => (
                <SelectItem key={option.valeur} value={option.valeur}>
                  {option.libelle}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      </FormField>

      <FormField
        id="provisionnement-pays"
        label="Pays"
        required
        error={erreurs.country}
        help="Code ISO à deux lettres (par exemple CD pour la République démocratique du Congo)."
      >
        <Input
          value={pays}
          onChange={(evenement) => {
            setPays(evenement.target.value.toUpperCase());
            setErreurs((precedent) => ({
              ...precedent,
              country: undefined,
              general: undefined,
            }));
          }}
          autoComplete="off"
          maxLength={2}
          placeholder="CD"
        />
      </FormField>

      <FormField
        id="provisionnement-domaine"
        label="Domaine"
        required
        error={erreurs.domain}
        help="Doit être unique sur la plateforme ; les majuscules et le point final sont normalisés."
      >
        <Input
          value={domaine}
          onChange={(evenement) => {
            setDomaine(evenement.target.value);
            setErreurs((precedent) => ({
              ...precedent,
              domain: undefined,
              general: undefined,
            }));
          }}
          autoComplete="off"
          placeholder="ecole-horizons.cd"
        />
      </FormField>

      <FormField
        id="provisionnement-email-admin"
        label="Adresse e-mail de l'administrateur initial"
        required
        error={erreurs.initial_admin_email}
        help="L'invitation expirante est envoyée à cette adresse avec le rôle administrateur initial."
      >
        <Input
          type="email"
          value={emailAdmin}
          onChange={(evenement) => {
            setEmailAdmin(evenement.target.value);
            setErreurs((precedent) => ({
              ...precedent,
              initial_admin_email: undefined,
              general: undefined,
            }));
          }}
          autoComplete="off"
          placeholder="direction@ecole-horizons.cd"
        />
      </FormField>

      <FormField
        id="provisionnement-duree"
        label="Durée de validité de l'invitation"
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
        aria-labelledby="apercu-provisionnement-titre"
        className="flex flex-col gap-2 rounded-md border border-neutral-200 bg-neutral-50 p-4"
      >
        <h2
          id="apercu-provisionnement-titre"
          className="flex items-center gap-2 text-body font-semibold text-neutral-950"
        >
          <Mail aria-hidden="true" className="size-5 shrink-0" />
          Aperçu du provisionnement
        </h2>
        <dl className="flex flex-col gap-1 text-caption text-neutral-700">
          <div className="flex flex-wrap gap-1">
            <dt className="font-medium text-neutral-950">Établissement :</dt>
            <dd className="break-words">{nom.trim() || "—"}</dd>
          </div>
          <div className="flex flex-wrap gap-1">
            <dt className="font-medium text-neutral-950">Type :</dt>
            <dd>{typeChoisi ? typeChoisi.libelle : "—"}</dd>
          </div>
          <div className="flex flex-wrap gap-1">
            <dt className="font-medium text-neutral-950">Pays :</dt>
            <dd>{pays.trim().toUpperCase() || "—"}</dd>
          </div>
          <div className="flex flex-wrap gap-1">
            <dt className="font-medium text-neutral-950">Domaine :</dt>
            <dd className="break-words">{domaine.trim() || "—"}</dd>
          </div>
          <div className="flex flex-wrap gap-1">
            <dt className="font-medium text-neutral-950">
              Administrateur initial :
            </dt>
            <dd className="break-words">{emailAdmin.trim() || "—"}</dd>
          </div>
          <div className="flex flex-wrap gap-1">
            <dt className="font-medium text-neutral-950">Validité :</dt>
            <dd>{dureeChoisie.libelle}</dd>
          </div>
        </dl>
        <p className="text-caption text-neutral-700">
          L&apos;établissement est créé en état « En configuration ». Le lien
          d&apos;activation de l&apos;administrateur initial n&apos;est
          transmis que par e-mail et n&apos;est jamais affiché ici.
        </p>
      </section>

      {erreurs.general ? (
        <p
          role="alert"
          className="flex items-start gap-2 rounded-md border border-danger-600 bg-danger-bg px-3 py-2 text-small text-danger-600"
        >
          <CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
          <span>{erreurs.general}</span>
        </p>
      ) : null}

      <div className="flex justify-end">
        <Button
          type="submit"
          loading={envoi}
          loadingText="Création de l'établissement…"
        >
          <UserPlus aria-hidden="true" className="size-4" />
          Créer l&apos;établissement et inviter l&apos;administrateur
        </Button>
      </div>
    </form>
  );
}
