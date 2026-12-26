"use client";

import * as React from "react";
import { CircleAlert, CircleSlash, Power, Search, Trash2 } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { ErrorState } from "@/components/patterns/error-state";
import {
  FormErrorSummary,
  type FormErrorSummaryItem,
} from "@/components/patterns/form-error-summary";
import { FormField } from "@/components/patterns/form-field";
import { EntetePage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import {
  basculerActivationRolePersonnalise,
  creerRolePersonnalise,
  lireRolePersonnalise,
  listerPermissionsTenant,
  modifierRolePersonnalise,
  supprimerRolePersonnalise,
  type PermissionTenant,
  type RolePersonnalise,
} from "@/lib/api/roles";
import { SessionExpiree } from "@/features/compte/etats-acces";
import {
  ChoixCible,
  LIBELLES_CIBLE,
  PorteeNommee,
  PucesCibles,
} from "@/features/roles/cibles";
import { useConfirmationRole } from "@/features/roles/confirmation";
import { Droit, PuceDomaine } from "@/features/roles/droits-lisibles";
import {
  aUnEffet,
  grouperPermissions,
  libellePermission,
} from "@/features/roles/permissions-lisibles";
import { AvisSecondFacteur } from "@/features/roles/second-facteur-impose";
import { naviguerVers } from "@/lib/navigation";
import {
  LIBELLES_TYPE_PORTEE,
  TYPES_PORTEE,
  trierPortees,
  type PorteeRole,
  type TypePortee,
} from "@/lib/roles/portee";

/**
 * Éditeur d'un rôle personnalisé (US-03-02, US-03-03, US-03-04, FR-IAM-005,
 * FR-IAM-006, FR-IAM-008, FR-IAM-014, UX-IAM-05).
 *
 * Sans `roleId`, compose un nouveau rôle ; avec `roleId`, modifie un rôle
 * existant (le code reste immuable). La liste ne propose que des permissions
 * de tenant (`saas.*` exclues), en français, regroupées par domaine. Seules les
 * permissions que l'acteur détient (`attribuable`, US-03-04) sont
 * sélectionnables ; les autres sont désactivées et signalées. La portée du
 * rôle est « Établissement » par défaut ; l'éditeur permet de la restreindre à
 * des campus, niveaux, grades, sections et classes, autant qu'il en faut, choisis
 * par leur nom (sans choix = tout le type) — sans jamais dépasser la portée détenue par l'acteur (contrôle serveur
 * `403 PRIVILEGE_ESCALATION`). Modifier ou réactiver un rôle sensible demande de
 * confirmer son identité. Le récapitulatif affiche à tout moment les
 * permissions sélectionnées et la portée courante. Un rôle utilisé peut être
 * désactivé mais sa suppression exige la saisie exacte de son code. Création,
 * modification de portée, bascule et suppression sont auditées côté API.
 */

const CODE_ROLE = /^[A-Z][A-Z0-9_]{1,63}$/;
const LONGUEUR_MAX_NOM = 100;
const LONGUEUR_MAX_DESCRIPTION = 300;

type Erreurs = {
  name?: string;
  code?: string;
  description?: string;
  permissions?: string;
  scopes?: string;
  general?: string;
};

type Etat =
  | { phase: "chargement" }
  | { phase: "pret" }
  | { phase: "expiree" }
  | { phase: "introuvable" }
  | { phase: "panne"; requestId?: string };

function normaliserTexte(texte: string): string {
  return texte
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase();
}

function construireResume(erreurs: Erreurs): FormErrorSummaryItem[] {
  const items: FormErrorSummaryItem[] = [];
  if (erreurs.name) {
    items.push({
      fieldId: "role-name",
      label: "Nom du rôle",
      message: erreurs.name,
    });
  }
  if (erreurs.code) {
    items.push({
      fieldId: "role-code",
      label: "Code du rôle",
      message: erreurs.code,
    });
  }
  if (erreurs.description) {
    items.push({
      fieldId: "role-description",
      label: "Description",
      message: erreurs.description,
    });
  }
  if (erreurs.permissions) {
    items.push({
      fieldId: "role-permissions",
      label: "Permissions",
      message: erreurs.permissions,
    });
  }
  if (erreurs.scopes) {
    items.push({
      fieldId: "role-scopes",
      label: "Portée du rôle",
      message: erreurs.scopes,
    });
  }
  if (erreurs.general) {
    items.push({
      fieldId: "role-formulaire",
      label: "Enregistrement",
      message: erreurs.general,
    });
  }
  return items;
}

function messageErreurServeur(
  code: string,
  requestId?: string,
): string {
  const reference = requestId ? ` (référence : ${requestId})` : "";
  if (code === "VALIDATION_ERROR") {
    return `L'enregistrement a été refusé. Corrigez les champs signalés puis réessayez.${reference}`;
  }
  return `L'enregistrement n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support.${reference}`;
}

export type EditeurRolePersonnaliseProps = {
  /** Identifiant du rôle à modifier ; absent en création. */
  roleId?: string;
};

export function EditeurRolePersonnalise({
  roleId,
}: EditeurRolePersonnaliseProps) {
  const enCreation = roleId === undefined;

  const [etat, setEtat] = React.useState<Etat>({ phase: "chargement" });
  const [catalogue, setCatalogue] = React.useState<PermissionTenant[]>([]);
  const [attribuables, setAttribuables] = React.useState<string[]>([]);
  const [role, setRole] = React.useState<RolePersonnalise | null>(null);

  const [nom, setNom] = React.useState("");
  const [code, setCode] = React.useState("");
  const [description, setDescription] = React.useState("");
  const [selection, setSelection] = React.useState<string[]>([]);
  const [portees, setPortees] = React.useState<PorteeRole[]>([]);
  const [recherche, setRecherche] = React.useState("");

  const [erreurs, setErreurs] = React.useState<Erreurs>({});
  const [resumeErreurs, setResumeErreurs] = React.useState<
    FormErrorSummaryItem[]
  >([]);
  const resumeRef = React.useRef<HTMLDivElement>(null);
  const focuserResumeRef = React.useRef(false);
  const [succes, setSucces] = React.useState<string | null>(null);

  const [enregistrement, setEnregistrement] = React.useState(false);
  const [enBascule, setEnBascule] = React.useState(false);

  const [dialogueSuppression, setDialogueSuppression] = React.useState(false);
  const [enSuppression, setEnSuppression] = React.useState(false);
  const [erreurSuppression, setErreurSuppression] = React.useState<
    string | undefined
  >(undefined);

  const lanceRef = React.useRef(false);
  const { confirmer, dialogue } = useConfirmationRole("role.update");

  const charger = React.useCallback(async () => {
    setEtat({ phase: "chargement" });
    const resultatCatalogue = await listerPermissionsTenant();
    if (!resultatCatalogue.ok) {
      if (resultatCatalogue.code === "SESSION_INVALID") {
        setEtat({ phase: "expiree" });
        return;
      }
      setEtat({ phase: "panne", requestId: resultatCatalogue.requestId });
      return;
    }

    if (roleId !== undefined) {
      const resultatRole = await lireRolePersonnalise(roleId);
      if (!resultatRole.ok) {
        if (resultatRole.code === "SESSION_INVALID") {
          setEtat({ phase: "expiree" });
          return;
        }
        if (resultatRole.code === "ROLE_NOT_FOUND") {
          setEtat({ phase: "introuvable" });
          return;
        }
        setEtat({ phase: "panne", requestId: resultatRole.requestId });
        return;
      }
      const roleCharge = resultatRole.donnees;
      setRole(roleCharge);
      setNom(roleCharge.name);
      setCode(roleCharge.code);
      setDescription(roleCharge.description);
      setSelection([...roleCharge.permissions].sort((a, b) => a.localeCompare(b)));
      setPortees(trierPortees(roleCharge.scopes));
    } else {
      setRole(null);
      setNom("");
      setCode("");
      setDescription("");
      setSelection([]);
      setPortees([]);
    }

    setCatalogue(resultatCatalogue.donnees);
    setAttribuables(resultatCatalogue.attribuables);
    setRecherche("");
    setErreurs({});
    setResumeErreurs([]);
    setSucces(null);
    setEtat({ phase: "pret" });
  }, [roleId]);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void charger();
  }, [charger]);

  React.useEffect(() => {
    // Ne ramène le focus sur le résumé qu'après une soumission refusée : un
    // effacement de champ en cours de saisie ne doit pas voler le focus.
    if (focuserResumeRef.current && resumeErreurs.length > 0) {
      focuserResumeRef.current = false;
      resumeRef.current?.focus();
    }
  }, [resumeErreurs]);

  const domaines = React.useMemo(() => {
    const requete = normaliserTexte(recherche.trim());
    return grouperPermissions(catalogue, (permission) => permission.code)
      .map((domaine) => ({
        ...domaine,
        total: domaine.elements.length,
        elements: domaine.elements.filter((permission) =>
          normaliserTexte(
            `${permission.code} ${permission.description} ${permission.domain} ${domaine.libelle}`,
          ).includes(requete),
        ),
      }))
      .filter((domaine) => domaine.elements.length > 0);
  }, [catalogue, recherche]);

  const selectionTriee = React.useMemo(
    () => [...selection].sort((a, b) => a.localeCompare(b)),
    [selection],
  );

  const codesAttribuables = React.useMemo(
    () => new Set(attribuables),
    [attribuables],
  );

  function signalerErreurs(prochaines: Erreurs) {
    focuserResumeRef.current = true;
    setErreurs(prochaines);
    setResumeErreurs(construireResume(prochaines));
  }

  function effacerErreur(cle: keyof Erreurs) {
    if (erreurs[cle] === undefined) return;
    const suivantes = { ...erreurs };
    delete suivantes[cle];
    setErreurs(suivantes);
    setResumeErreurs(construireResume(suivantes));
  }

  function valider(): Erreurs {
    const prochaines: Erreurs = {};
    const nomNet = nom.trim();
    if (nomNet === "") {
      prochaines.name = "Le nom du rôle est obligatoire.";
    } else if (nomNet.length > LONGUEUR_MAX_NOM) {
      prochaines.name = `Le nom du rôle ne doit pas dépasser ${LONGUEUR_MAX_NOM} caractères.`;
    }

    const descriptionNette = description.trim();
    if (descriptionNette === "") {
      prochaines.description = "La description du rôle est obligatoire.";
    } else if (descriptionNette.length > LONGUEUR_MAX_DESCRIPTION) {
      prochaines.description = `La description du rôle ne doit pas dépasser ${LONGUEUR_MAX_DESCRIPTION} caractères.`;
    }

    if (enCreation) {
      const codeNet = code.trim();
      if (codeNet === "") {
        prochaines.code = "Le code de rôle est obligatoire.";
      } else if (!CODE_ROLE.test(codeNet)) {
        prochaines.code =
          "Le code doit commencer par une majuscule et ne contenir que des majuscules, des chiffres et des underscores (2 à 64 caractères).";
      }
    }

    if (selection.length === 0) {
      prochaines.permissions = "Sélectionnez au moins une permission de tenant.";
    }
    return prochaines;
  }

  function appliquerErreurServeur(
    codeErreur: string,
    details: string[],
    requestId?: string,
  ) {
    if (codeErreur === "SESSION_INVALID") {
      setEtat({ phase: "expiree" });
      return;
    }
    if (codeErreur === "ROLE_NOT_FOUND") {
      setEtat({ phase: "introuvable" });
      return;
    }
    if (codeErreur === "STEP_UP_REQUIRED") {
      signalerErreurs({
        general:
          "Votre identité n'a pas été confirmée : rien n'a été enregistré.",
      });
      return;
    }
    if (codeErreur === "VERSION_CONFLICT") {
      signalerErreurs({
        general:
          "Quelqu'un d'autre vient de modifier ce rôle : rien n'a été enregistré. Rechargez la page pour voir sa version, puis refaites votre changement.",
      });
      return;
    }
    if (codeErreur === "ROLE_CODE_TAKEN") {
      signalerErreurs({
        code: "Ce code est déjà utilisé par un autre rôle personnalisé de l'établissement.",
      });
      return;
    }
    if (codeErreur === "PRIVILEGE_ESCALATION") {
      const prochaines: Erreurs = {};
      for (const detail of details) {
        if (detail.startsWith("permissions")) {
          prochaines.permissions =
            "Vous ne pouvez attribuer que des permissions que vous détenez.";
        } else if (detail.startsWith("scopes")) {
          prochaines.scopes =
            "La portée demandée ne peut pas dépasser la portée qui vous est attribuée.";
        }
      }
      if (Object.keys(prochaines).length === 0) {
        const reference = requestId ? ` (référence : ${requestId})` : "";
        prochaines.general = `Vous ne pouvez attribuer que des droits que vous détenez, dans une portée au moins égale.${reference}`;
      }
      signalerErreurs(prochaines);
      return;
    }
    if (codeErreur === "VALIDATION_ERROR" && details.length > 0) {
      const prochaines: Erreurs = {};
      const autres: string[] = [];
      for (const detail of details) {
        const separateur = detail.indexOf(" : ");
        const cle = separateur > 0 ? detail.slice(0, separateur) : "";
        const message =
          separateur > 0 ? detail.slice(separateur + 3) : detail;
        if (cle === "name") {
          prochaines.name = prochaines.name
            ? `${prochaines.name} ${message}`
            : message;
        } else if (cle === "code") {
          prochaines.code = prochaines.code
            ? `${prochaines.code} ${message}`
            : message;
        } else if (cle === "description") {
          prochaines.description = prochaines.description
            ? `${prochaines.description} ${message}`
            : message;
        } else if (cle === "permissions") {
          prochaines.permissions = prochaines.permissions
            ? `${prochaines.permissions} ${message}`
            : message;
        } else if (cle === "scopes") {
          prochaines.scopes = prochaines.scopes
            ? `${prochaines.scopes} ${message}`
            : message;
        } else {
          autres.push(detail);
        }
      }
      if (autres.length > 0) {
        prochaines.general = `L'enregistrement a été refusé : ${autres.join(" ")}`;
      }
      if (Object.keys(prochaines).length === 0) {
        prochaines.general = messageErreurServeur(codeErreur, requestId);
      }
      signalerErreurs(prochaines);
      return;
    }
    signalerErreurs({
      general: messageErreurServeur(codeErreur, requestId),
    });
  }

  function basculerPermission(codePermission: string, coche: boolean) {
    if (coche && !codesAttribuables.has(codePermission)) return;
    setSelection((precedente) => {
      const suivante = coche
        ? Array.from(new Set([...precedente, codePermission]))
        : precedente.filter((element) => element !== codePermission);
      return suivante.sort((a, b) => a.localeCompare(b));
    });
    effacerErreur("permissions");
    setSucces(null);
  }

  function basculerPortee(type: TypePortee, coche: boolean) {
    setPortees((precedentes) => {
      const autres = precedentes.filter((portee) => portee.type !== type);
      return trierPortees(coche ? [...autres, { type, id: null }] : autres);
    });
    effacerErreur("scopes");
    setSucces(null);
  }

  /** Remplace les entités visées d'un type ; sans entité, tout le type est couvert. */
  function viserEntites(type: TypePortee, ids: string[]) {
    setPortees((precedentes) =>
      trierPortees([
        ...precedentes.filter((portee) => portee.type !== type),
        ...(ids.length > 0
          ? ids.map((id) => ({ type, id }))
          : [{ type, id: null }]),
      ]),
    );
    effacerErreur("scopes");
    setSucces(null);
  }

  async function enregistrer(
    evenement: React.FormEvent<HTMLFormElement>,
  ) {
    evenement.preventDefault();
    if (enregistrement) return;
    setSucces(null);

    const prochaines = valider();
    if (Object.keys(prochaines).length > 0) {
      signalerErreurs(prochaines);
      return;
    }
    setErreurs({});
    setResumeErreurs([]);

    setEnregistrement(true);
    const saisie = {
      name: nom.trim(),
      description: description.trim(),
      permissions: [...selection].sort((a, b) => a.localeCompare(b)),
      scopes: portees,
    };
    const resultat = await confirmer(() =>
      roleId !== undefined
        ? modifierRolePersonnalise(roleId, { ...saisie, version: role?.version })
        : creerRolePersonnalise({ ...saisie, code: code.trim() }),
    );
    setEnregistrement(false);

    if (!resultat.ok) {
      appliquerErreurServeur(
        resultat.code,
        resultat.details,
        resultat.requestId,
      );
      return;
    }

    if (roleId === undefined) {
      naviguerVers(`/roles/personnalises/${resultat.donnees.id}`);
      return;
    }

    const roleEnregistre = resultat.donnees;
    setRole(roleEnregistre);
    setNom(roleEnregistre.name);
    setDescription(roleEnregistre.description);
    setSelection(
      [...roleEnregistre.permissions].sort((a, b) => a.localeCompare(b)),
    );
    setPortees(trierPortees(roleEnregistre.scopes));
    setSucces("Le rôle personnalisé a été enregistré.");
  }

  async function basculerActivation() {
    if (!role || enBascule) return;
    setSucces(null);
    setEnBascule(true);
    const resultat = await confirmer(() =>
      basculerActivationRolePersonnalise(role.id, !role.active),
    );
    setEnBascule(false);
    if (!resultat.ok) {
      appliquerErreurServeur(
        resultat.code,
        resultat.details,
        resultat.requestId,
      );
      return;
    }
    setRole(resultat.donnees);
    setSucces(
      resultat.donnees.active
        ? "Le rôle personnalisé est activé."
        : "Le rôle personnalisé est désactivé.",
    );
  }

  function ouvrirSuppression() {
    setErreurSuppression(undefined);
    setDialogueSuppression(true);
  }

  async function confirmerSuppression() {
    if (!role || enSuppression) return;
    setEnSuppression(true);
    setErreurSuppression(undefined);
    const resultat = await supprimerRolePersonnalise(
      role.id,
      role.used ? role.code : undefined,
    );
    setEnSuppression(false);
    if (!resultat.ok) {
      if (resultat.code === "SESSION_INVALID") {
        setDialogueSuppression(false);
        setEtat({ phase: "expiree" });
        return;
      }
      if (resultat.code === "PRIVILEGE_ESCALATION") {
        setErreurSuppression(
          "Ce rôle donne des droits au-delà des vôtres : vous ne pouvez pas le supprimer.",
        );
        return;
      }
      if (resultat.code === "ROLE_IN_USE") {
        setErreurSuppression(
          "Ce rôle est utilisé : désactivez-le ou confirmez sa suppression avec son code.",
        );
        return;
      }
      setErreurSuppression(
        "La suppression n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support.",
      );
      return;
    }
    naviguerVers("/roles/personnalises");
  }

  if (etat.phase === "chargement") {
    return (
      <SkeletonTable
        rows={6}
        columns={2}
        label="Chargement du rôle personnalisé…"
      />
    );
  }

  if (etat.phase === "panne") {
    return (
      <ErrorState
        description="Le chargement du rôle personnalisé n'a pas pu aboutir. Réessayez ; si le problème persiste, communiquez la référence suivante à votre support."
        requestId={etat.requestId}
        onRetry={() => {
          void charger();
        }}
      />
    );
  }

  if (etat.phase === "introuvable") {
    return (
      <div className="flex max-w-texte flex-col items-start gap-4">
        <ErrorState
          title="Rôle personnalisé introuvable"
          description="Ce rôle personnalisé n'existe pas ou a été supprimé. Revenez à la liste pour choisir un autre rôle."
        />
        <Button
          type="button"
          variant="secondary"
          onClick={() => naviguerVers("/roles/personnalises")}
        >
          Retour aux rôles personnalisés
        </Button>
      </div>
    );
  }

  if (etat.phase === "expiree") {
    return (
      <SessionExpiree>
        Connectez-vous à nouveau pour composer les rôles de votre établissement.
      </SessionExpiree>
    );
  }

  const roleExistant = enCreation ? null : role;
  // Changer un rôle, même pour le réduire, demande de pouvoir l'accorder.
  const horsDroits =
    roleExistant?.permissions.some((code) => !codesAttribuables.has(code)) ??
    false;
  const choisies = new Set(selection);

  return (
    <>
      <EntetePage
        titre={roleExistant?.name ?? "Nouveau rôle personnalisé"}
        contexte={
          roleExistant ? (
            <span className="flex flex-wrap items-center gap-x-4 gap-y-1">
              {roleExistant.active ? (
                <Statut>Actif</Statut>
              ) : (
                <Statut ton="neutral" icone={CircleSlash}>
                  Désactivé
                </Statut>
              )}
              <Statut>
                {roleExistant.used
                  ? `Utilisé (${roleExistant.used_count})`
                  : "Non utilisé"}
              </Statut>
            </span>
          ) : (
            "Nommez le rôle, choisissez ce qu'il permet, puis où il vaut."
          )
        }
        actions={
          <Button
            type="button"
            variant="secondary"
            onClick={() => naviguerVers("/roles/personnalises")}
          >
            Retour aux rôles personnalisés
          </Button>
        }
      />

      {succes ? <Alerte ton="succes" titre={succes} /> : null}
      {horsDroits ? (
        <Alerte ton="attention" titre="Vous pouvez lire ce rôle, pas le changer">
          Il donne des droits que vous ne détenez pas. Adressez-vous à une
          personne qui les détient.
        </Alerte>
      ) : null}

      <form
        noValidate
        onSubmit={(evenement) => {
          void enregistrer(evenement);
        }}
        className="grid gap-x-14 gap-y-10 lg:grid-cols-[minmax(0,1fr)_19rem]"
      >
        <fieldset
          disabled={horsDroits}
          className="flex min-w-0 flex-col gap-10"
        >
          <FormErrorSummary ref={resumeRef} errors={resumeErreurs} />

          {erreurs.general ? (
            <p
              id="role-formulaire"
              role="alert"
              tabIndex={-1}
              className="flex items-start gap-2 rounded-md bg-danger-fond px-4 py-3 text-small text-danger"
            >
              <CircleAlert
                aria-hidden="true"
                className="mt-0.5 size-4 shrink-0"
              />
              <span>{erreurs.general}</span>
            </p>
          ) : null}

          <div className="flex max-w-formulaire flex-col gap-5">
            <FormField
              id="role-name"
              label="Nom du rôle"
              required
              error={erreurs.name}
              counter={`${nom.length}/${LONGUEUR_MAX_NOM}`}
            >
              <Input
                value={nom}
                onChange={(evenement) => {
                  setNom(evenement.target.value);
                  effacerErreur("name");
                  setSucces(null);
                }}
                maxLength={LONGUEUR_MAX_NOM}
                autoComplete="off"
                placeholder="Ex. Surveillant adjoint"
              />
            </FormField>

            <FormField
              id="role-code"
              label="Code du rôle"
              required
              error={erreurs.code}
              help={
                enCreation
                  ? "Majuscules, chiffres et underscore, 2 à 64 caractères. Le code n'est plus modifiable après la création."
                  : "Le code d'un rôle personnalisé n'est pas modifiable."
              }
            >
              <Input
                value={code}
                onChange={(evenement) => {
                  setCode(evenement.target.value.toUpperCase());
                  effacerErreur("code");
                  setSucces(null);
                }}
                readOnly={!enCreation}
                autoComplete="off"
                placeholder="Ex. SURVEILLANT_ADJOINT"
              />
            </FormField>

            <FormField
              id="role-description"
              label="Description"
              required
              error={erreurs.description}
              counter={`${description.length}/${LONGUEUR_MAX_DESCRIPTION}`}
            >
              <Textarea
                value={description}
                onChange={(evenement) => {
                  setDescription(evenement.target.value);
                  effacerErreur("description");
                  setSucces(null);
                }}
                maxLength={LONGUEUR_MAX_DESCRIPTION}
                rows={3}
                placeholder="Décrivez les responsabilités couvertes par ce rôle."
              />
            </FormField>
          </div>

          <section
            aria-labelledby="role-permissions-titre"
            className="flex flex-col gap-5"
          >
            <div className="flex max-w-texte flex-col gap-1">
              <h2
                id="role-permissions-titre"
                className="text-title font-semibold"
              >
                Permissions de l&apos;établissement
              </h2>
              <p className="text-small text-texte-2">
                Seules les permissions de tenant sont proposées : un rôle
                personnalisé ne combine jamais de permissions globales de la
                plateforme SaaS. Vous ne pouvez sélectionner que les permissions
                que vous détenez : les autres sont désactivées.
              </p>
            </div>

            <div className="relative max-w-formulaire">
              <FormField
                id="role-permissions-recherche"
                label="Rechercher une permission"
              >
                <Input
                  value={recherche}
                  onChange={(evenement) => setRecherche(evenement.target.value)}
                  onKeyDown={(evenement) => {
                    // Entrée cherche ; elle n'envoie pas un rôle à moitié composé.
                    if (evenement.key === "Enter") evenement.preventDefault();
                  }}
                  autoComplete="off"
                  placeholder="Ex. élève, notes, paiement…"
                  className="pr-11"
                />
              </FormField>
              <Search
                aria-hidden="true"
                strokeWidth={1.75}
                className="pointer-events-none absolute right-3.5 bottom-3.5 size-4.5 text-texte-3"
              />
            </div>

            <fieldset
              id="role-permissions"
              tabIndex={-1}
              aria-describedby={
                erreurs.permissions ? "role-permissions-erreur" : undefined
              }
              className="flex min-w-0 flex-col gap-8"
            >
              <legend className="mb-5 text-small font-semibold">
                Sélectionnez au moins une permission
              </legend>
              {domaines.length === 0 ? (
                <p className="text-small text-texte-2">
                  Aucune permission ne correspond à « {recherche.trim()} ».
                </p>
              ) : (
                domaines.map((domaine) => (
                  <div key={domaine.cle} className="flex flex-col gap-3">
                    <PuceDomaine
                      domaine={domaine}
                      nombre={domaine.total}
                    />
                    <ul className="grid gap-x-8 md:grid-cols-2">
                      {domaine.elements.map((permission) => {
                        const cochee = choisies.has(permission.code);
                        const attribuable = codesAttribuables.has(
                          permission.code,
                        );
                        const verrouillee = !attribuable && !cochee;
                        return (
                          <li key={permission.code} className="flex flex-col">
                            <div className="flex items-start gap-3 py-2">
                              <Checkbox
                                id={`permission-${permission.code}`}
                                checked={cochee}
                                disabled={verrouillee}
                                aria-describedby={
                                  !attribuable
                                    ? `permission-${permission.code}-indice`
                                    : undefined
                                }
                                onCheckedChange={(valeur) =>
                                  basculerPermission(
                                    permission.code,
                                    valeur === true,
                                  )
                                }
                              />
                              <label
                                htmlFor={`permission-${permission.code}`}
                                className="min-w-0 flex-1 cursor-pointer has-disabled:cursor-default"
                              >
                                <Droit
                                  code={permission.code}
                                  phrase={permission.description.replace(
                                    /\.$/,
                                    "",
                                  )}
                                />
                              </label>
                            </div>
                            {!attribuable ? (
                              <p
                                id={`permission-${permission.code}-indice`}
                                className={`pb-2 pl-8 text-caption ${
                                  cochee ? "text-danger" : "text-texte-2"
                                }`}
                              >
                                {cochee
                                  ? "Le rôle la donne, mais vous ne la détenez pas."
                                  : "Vous ne détenez pas cette permission : elle ne peut pas être sélectionnée."}
                              </p>
                            ) : null}
                          </li>
                        );
                      })}
                    </ul>
                  </div>
                ))
              )}
            </fieldset>

            {erreurs.permissions ? (
              <p
                id="role-permissions-erreur"
                role="alert"
                className="flex items-start gap-1.5 text-small text-danger"
              >
                <CircleAlert
                  aria-hidden="true"
                  className="mt-0.5 size-4 shrink-0"
                />
                <span>{erreurs.permissions}</span>
              </p>
            ) : null}
          </section>

          <section
            aria-labelledby="role-portee-titre"
            className="flex flex-col gap-5"
          >
            <div className="flex max-w-texte flex-col gap-1">
              <h2 id="role-portee-titre" className="text-title font-semibold">
                Portée du rôle
              </h2>
              <p className="text-small text-texte-2">
                Par défaut, le rôle vaut dans tout l&apos;établissement. Pour le
                limiter, cochez un type de cible, puis choisissez une ou
                plusieurs entités ; sans choix, il vaut pour toutes. Vous ne pouvez pas
                accorder une portée plus large que la vôtre.
              </p>
            </div>

            <fieldset
              id="role-scopes"
              tabIndex={-1}
              aria-describedby={
                erreurs.scopes ? "role-scopes-erreur" : undefined
              }
              className="min-w-0"
            >
              <legend className="mb-3 text-small font-semibold">
                Types de portée (aucune sélection = Établissement)
              </legend>
              <ul className="grid items-start gap-x-8 gap-y-3 md:grid-cols-3">
                {TYPES_PORTEE.map((type) => {
                  const visees = portees.filter(
                    (element) => element.type === type,
                  );
                  const ids = visees.flatMap(({ id }) => id ?? []);
                  const libelle = LIBELLES_TYPE_PORTEE[type];
                  return (
                    <li key={type} className="flex flex-col gap-3">
                      <div className="flex min-h-8 items-center gap-3">
                        <Checkbox
                          id={`portee-${type}`}
                          checked={visees.length > 0}
                          onCheckedChange={(valeur) =>
                            basculerPortee(type, valeur === true)
                          }
                        />
                        <label
                          htmlFor={`portee-${type}`}
                          className="cursor-pointer text-small font-medium"
                        >
                          {libelle}
                        </label>
                      </div>
                      {/* Un compte ne gère qu'un établissement : rien à choisir. */}
                      {visees.length > 0 && type !== "school" ? (
                        <>
                          <PucesCibles
                            cibles={visees.filter(({ id }) => id !== null)}
                            surRetrait={(retiree) =>
                              viserEntites(
                                type,
                                ids.filter((id) => id !== retiree.id),
                              )
                            }
                          />
                          <FormField
                            id={`portee-${type}-cible`}
                            label={LIBELLES_CIBLE[type]}
                          >
                            {(controlProps) => (
                              <ChoixCible
                                {...controlProps}
                                type={type}
                                valeur={null}
                                invite={ids.length > 0 ? "En ajouter…" : undefined}
                                exclues={visees}
                                surChangement={(id) => {
                                  if (id) viserEntites(type, [...ids, id]);
                                }}
                              />
                            )}
                          </FormField>
                        </>
                      ) : null}
                    </li>
                  );
                })}
              </ul>
            </fieldset>

            {erreurs.scopes ? (
              <p
                id="role-scopes-erreur"
                role="alert"
                className="flex items-start gap-1.5 text-small text-danger"
              >
                <CircleAlert
                  aria-hidden="true"
                  className="mt-0.5 size-4 shrink-0"
                />
                <span>{erreurs.scopes}</span>
              </p>
            ) : null}
          </section>
        </fieldset>

        {/* Le rôle qu'on compose, toujours sous les yeux avec son bouton. */}
        <section
          aria-labelledby="role-selection-titre"
          data-slot="permissions-selectionnees"
          className="flex max-h-[calc(100dvh-7rem)] flex-col gap-4 self-start rounded-xl bg-structure p-5 lg:sticky lg:top-20"
        >
          <div className="flex flex-col gap-0.5">
            <h2 id="role-selection-titre" className="text-headline font-semibold">
              Permissions sélectionnées (
              {selectionTriee.filter(aUnEffet).length})
            </h2>
            <p className="text-small break-words text-texte-2">
              Portée : <PorteeNommee scopes={portees} />
            </p>
          </div>
          {catalogue.some(
            (permission) =>
              permission.mfa_required && choisies.has(permission.code),
          ) ? (
            <AvisSecondFacteur />
          ) : null}
          {selectionTriee.length === 0 ? (
            <p className="text-small text-texte-2">
              Aucune permission sélectionnée pour l&apos;instant.
            </p>
          ) : (
            <ul className="flex min-h-0 flex-col gap-4 overflow-y-auto">
              {grouperPermissions(selectionTriee, (element) => element).map(
                (domaine) => (
                  <li key={domaine.cle} className="flex flex-col items-start gap-2">
                    <PuceDomaine domaine={domaine} />
                    <ul className="flex flex-col gap-1.5">
                      {domaine.elements.map((codePermission) => (
                        <li key={codePermission}>
                          <Droit
                            code={codePermission}
                            phrase={
                              libellePermission(codePermission) ??
                              "Permission sélectionnée"
                            }
                          />
                        </li>
                      ))}
                    </ul>
                  </li>
                ),
              )}
            </ul>
          )}
          {horsDroits ? null : (
            <Button
              type="submit"
              size="lg"
              loading={enregistrement}
              loadingText="Enregistrement…"
            >
              {enCreation ? "Créer le rôle" : "Enregistrer les modifications"}
            </Button>
          )}
        </section>
      </form>

      {roleExistant && !horsDroits ? (
        <section
          aria-labelledby="role-cycle-titre"
          className="flex max-w-texte flex-col gap-3 border-t border-separateur pt-8"
        >
          <h2 id="role-cycle-titre" className="text-title font-semibold">
            Cycle de vie du rôle
          </h2>
          <p className="text-small text-texte-2">
            {roleExistant.used
              ? `Ce rôle est utilisé (${roleExistant.used_count}). Vous pouvez le désactiver ou le réactiver à tout moment ; sa suppression exige la saisie exacte de son code.`
              : "Ce rôle n'est utilisé par aucun utilisateur. La désactivation suspend ses accès sans le supprimer ; la suppression est irréversible."}
          </p>
          <div className="flex flex-wrap gap-2">
            <Button
              type="button"
              variant="secondary"
              loading={enBascule}
              loadingText={
                roleExistant.active ? "Désactivation…" : "Activation…"
              }
              onClick={() => {
                void basculerActivation();
              }}
            >
              <Power aria-hidden="true" className="size-4.5" />
              {roleExistant.active ? "Désactiver le rôle" : "Activer le rôle"}
            </Button>
            <Button type="button" variant="danger" onClick={ouvrirSuppression}>
              <Trash2 aria-hidden="true" className="size-4.5" />
              Supprimer le rôle
            </Button>
          </div>
        </section>
      ) : null}

      {dialogue}

      {roleExistant ? (
        <ConfirmDialog
          open={dialogueSuppression}
          onOpenChange={(ouvert) => {
            if (!ouvert && enSuppression) return;
            setDialogueSuppression(ouvert);
            if (!ouvert) setErreurSuppression(undefined);
          }}
          title="Supprimer le rôle personnalisé"
          description={
            roleExistant.used ? (
              <>
                <p>
                  Ce rôle est utilisé ({roleExistant.used_count}) : sa
                  suppression est irréversible et les utilisateurs concernés
                  perdront les permissions associées. Vous pouvez aussi le
                  désactiver pour suspendre ses accès.
                </p>
                <p>
                  Saisissez le code du rôle pour confirmer cette suppression.
                </p>
              </>
            ) : (
              <p>
                Ce rôle n&apos;est utilisé par aucun utilisateur. La
                suppression est irréversible.
              </p>
            )
          }
          confirmLabel="Supprimer le rôle"
          variant="destructive"
          loading={enSuppression}
          loadingLabel="Suppression…"
          confirmationText={roleExistant.used ? roleExistant.code : undefined}
          error={erreurSuppression}
          onConfirm={() => {
            void confirmerSuppression();
          }}
        />
      ) : null}
    </>
  );
}
