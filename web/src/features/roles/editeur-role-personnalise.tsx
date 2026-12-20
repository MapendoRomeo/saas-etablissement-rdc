"use client";

import * as React from "react";
import {
  CircleAlert,
  CircleCheck,
  Power,
  Shield,
  Trash2,
} from "lucide-react";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { ErrorState } from "@/components/patterns/error-state";
import {
  FormErrorSummary,
  type FormErrorSummaryItem,
} from "@/components/patterns/form-error-summary";
import { FormField } from "@/components/patterns/form-field";
import { StatusBadge } from "@/components/patterns/status-badge";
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
import { naviguerVers } from "@/lib/navigation";
import {
  LIBELLES_TYPE_PORTEE,
  TYPES_PORTEE,
  decrirePortee,
  estIdentifiantUuid,
  type PorteeRole,
  type TypePortee,
} from "@/lib/roles/portee";

/**
 * Éditeur d'un rôle personnalisé (US-03-02, US-03-03, US-03-04, FR-IAM-005,
 * FR-IAM-006, FR-IAM-008, FR-IAM-014, UX-IAM-05).
 *
 * Sans `roleId`, compose un nouveau rôle ; avec `roleId`, modifie un rôle
 * existant (le code reste immuable). La matrice ne propose que des
 * permissions de tenant (`saas.*` exclues) regroupées par domaine. Seules les
 * permissions que l'acteur détient (`attribuable`, US-03-04) sont
 * sélectionnables ; les autres sont désactivées et signalées. La portée du
 * rôle est « Établissement » par défaut ; l'éditeur permet de la restreindre à
 * une ou plusieurs cibles parmi école, campus, niveau, grade, section et
 * classe, avec un identifiant facultatif par type (vide = tout le type) — sans
 * jamais dépasser la portée détenue par l'acteur (contrôle serveur
 * `403 PRIVILEGE_ESCALATION`). Le récapitulatif affiche à tout moment les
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

/** Portée en cours d'édition : `id` vide = tout le type est couvert. */
type PorteeSaisie = {
  type: TypePortee;
  id: string;
};

function porteesDepuisRole(scopes: PorteeRole[]): PorteeSaisie[] {
  return [...scopes]
    .sort(
      (a, b) =>
        TYPES_PORTEE.indexOf(a.type) - TYPES_PORTEE.indexOf(b.type),
    )
    .map((portee) => ({ type: portee.type, id: portee.id ?? "" }));
}

function porteesVersApi(portees: PorteeSaisie[]): PorteeRole[] {
  return [...portees]
    .sort(
      (a, b) =>
        TYPES_PORTEE.indexOf(a.type) - TYPES_PORTEE.indexOf(b.type),
    )
    .map((portee) => {
      const id = portee.id.trim();
      return { type: portee.type, id: id === "" ? null : id };
    });
}

type Etat =
  | { phase: "chargement" }
  | { phase: "pret" }
  | { phase: "expiree" }
  | { phase: "introuvable" }
  | { phase: "panne"; requestId?: string };

type GroupeDomaine = {
  domaine: string;
  permissions: PermissionTenant[];
};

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
  const [portees, setPortees] = React.useState<PorteeSaisie[]>([]);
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
      setPortees(porteesDepuisRole(roleCharge.scopes));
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

  const domaines = React.useMemo<GroupeDomaine[]>(() => {
    const groupes = new Map<string, PermissionTenant[]>();
    for (const permission of catalogue) {
      const existant = groupes.get(permission.domain);
      if (existant) existant.push(permission);
      else groupes.set(permission.domain, [permission]);
    }
    return Array.from(groupes.entries())
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([domaine, permissions]) => ({
        domaine,
        permissions: [...permissions].sort((a, b) =>
          a.code.localeCompare(b.code),
        ),
      }));
  }, [catalogue]);

  const domainesFiltres = React.useMemo<GroupeDomaine[]>(() => {
    const requete = normaliserTexte(recherche.trim());
    if (requete === "") return domaines;
    return domaines
      .map((groupe) => ({
        domaine: groupe.domaine,
        permissions: groupe.permissions.filter((permission) =>
          normaliserTexte(
            `${permission.code} ${permission.description} ${groupe.domaine}`,
          ).includes(requete),
        ),
      }))
      .filter((groupe) => groupe.permissions.length > 0);
  }, [domaines, recherche]);

  const descriptionsParCode = React.useMemo(() => {
    const table = new Map<string, string>();
    for (const permission of catalogue) {
      table.set(permission.code, permission.description);
    }
    return table;
  }, [catalogue]);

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
    } else if (
      selection.some((codePermission) => !codesAttribuables.has(codePermission))
    ) {
      prochaines.permissions =
        "Vous ne pouvez sélectionner que des permissions que vous détenez. Retirez les permissions non détenues.";
    }

    for (const portee of portees) {
      const id = portee.id.trim();
      if (id !== "" && !estIdentifiantUuid(id)) {
        prochaines.scopes = `L'identifiant de la portée « ${LIBELLES_TYPE_PORTEE[portee.type]} » n'est pas un identifiant valide (UUID attendu).`;
        break;
      }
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
      const suivantes = coche
        ? precedentes.some((portee) => portee.type === type)
          ? precedentes
          : [...precedentes, { type, id: "" }]
        : precedentes.filter((portee) => portee.type !== type);
      return [...suivantes].sort(
        (a, b) => TYPES_PORTEE.indexOf(a.type) - TYPES_PORTEE.indexOf(b.type),
      );
    });
    effacerErreur("scopes");
    setSucces(null);
  }

  function definirIdentifiantPortee(type: TypePortee, id: string) {
    setPortees((precedentes) =>
      precedentes.map((portee) =>
        portee.type === type ? { ...portee, id } : portee,
      ),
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
      scopes: porteesVersApi(portees),
    };
    const resultat =
      roleId !== undefined
        ? await modifierRolePersonnalise(roleId, saisie)
        : await creerRolePersonnalise({ ...saisie, code: code.trim() });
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
    setPortees(porteesDepuisRole(roleEnregistre.scopes));
    setSucces("Le rôle personnalisé a été enregistré.");
  }

  async function basculerActivation() {
    if (!role || enBascule) return;
    setSucces(null);
    setEnBascule(true);
    const resultat = await basculerActivationRolePersonnalise(
      role.id,
      !role.active,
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
      <p role="status" className="text-small text-neutral-700">
        Chargement du rôle personnalisé…
      </p>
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
      <div className="flex flex-col gap-4">
        <ErrorState
          title="Rôle personnalisé introuvable"
          description="Ce rôle personnalisé n'existe pas ou a été supprimé. Revenez à la liste pour choisir un autre rôle."
        />
        <Button
          type="button"
          variant="secondary"
          className="w-full"
          onClick={() => naviguerVers("/roles/personnalises")}
        >
          Retour aux rôles personnalisés
        </Button>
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
              Connectez-vous à nouveau pour composer les rôles de votre
              établissement.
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

  const roleExistant = enCreation ? null : role;
  const porteesApi = porteesVersApi(portees);
  const resumePortee = decrirePortee(porteesApi);

  return (
    <div className="flex flex-col gap-5">
      {roleExistant ? (
        <div className="flex flex-wrap items-center gap-2">
          {roleExistant.active ? (
            <StatusBadge tone="success" icon={CircleCheck}>
              Actif
            </StatusBadge>
          ) : (
            <StatusBadge tone="neutral" icon={CircleAlert}>
              Désactivé
            </StatusBadge>
          )}
          <StatusBadge tone="info" icon={Shield}>
            {roleExistant.scope === "tenant"
              ? "Établissement"
              : decrirePortee(roleExistant.scopes)}
          </StatusBadge>
          {roleExistant.used ? (
            <StatusBadge tone="warning" icon={Shield}>
              Utilisé ({roleExistant.used_count})
            </StatusBadge>
          ) : (
            <StatusBadge tone="neutral" icon={Shield}>
              Non utilisé
            </StatusBadge>
          )}
        </div>
      ) : null}

      {succes ? (
        <p
          role="status"
          data-slot="succes-role"
          className="flex items-start gap-2 rounded-md border border-success-600 bg-success-bg px-4 py-3 text-small text-neutral-950"
        >
          <CircleCheck
            aria-hidden="true"
            className="mt-0.5 size-5 shrink-0 text-success-600"
          />
          <span>{succes}</span>
        </p>
      ) : null}

      <form
        noValidate
        onSubmit={(evenement) => {
          void enregistrer(evenement);
        }}
        className="flex flex-col gap-5"
      >
        <FormErrorSummary ref={resumeRef} errors={resumeErreurs} />

        {erreurs.general ? (
          <p
            id="role-formulaire"
            role="alert"
            tabIndex={-1}
            className="flex items-start gap-2 rounded-md bg-danger-bg px-3 py-2 text-small text-danger-600"
          >
            <CircleAlert
              aria-hidden="true"
              className="mt-0.5 size-4 shrink-0"
            />
            <span>{erreurs.general}</span>
          </p>
        ) : null}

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
            rows={4}
            placeholder="Décrivez les responsabilités couvertes par ce rôle."
          />
        </FormField>

        <section
          aria-labelledby="role-portee-titre"
          className="flex flex-col gap-3 rounded-md border border-neutral-200 bg-neutral-50 p-4"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2
              id="role-portee-titre"
              className="text-body font-semibold text-neutral-950"
            >
              Portée du rôle
            </h2>
            <StatusBadge tone="info" icon={Shield}>
              Portée : {resumePortee}
            </StatusBadge>
          </div>
          <p className="text-small text-neutral-700">
            Par défaut, le rôle couvre tout l&apos;établissement. Cochez un ou
            plusieurs types de cible et, si besoin, précisez l&apos;identifiant
            de l&apos;entité visée ; sans identifiant, tout le type est couvert.
            La portée attribuée ne peut pas dépasser la portée qui vous est
            attribuée : une portée restreinte ne peut pas accorder la portée
            Établissement. Les données hors portée sont refusées côté serveur
            même lorsque la permission est accordée.
          </p>

          <fieldset
            id="role-scopes"
            tabIndex={-1}
            aria-describedby={erreurs.scopes ? "role-scopes-erreur" : undefined}
            className="flex flex-col gap-3"
          >
            <legend className="text-small font-medium text-neutral-700">
              Types de portée (aucune sélection = Établissement)
            </legend>
            <ul className="flex flex-col gap-3">
              {TYPES_PORTEE.map((type) => {
                const portee = portees.find((element) => element.type === type);
                const libelle = LIBELLES_TYPE_PORTEE[type];
                return (
                  <li key={type} className="flex flex-col gap-2">
                    <div className="flex items-start gap-3">
                      <Checkbox
                        id={`portee-${type}`}
                        checked={portee !== undefined}
                        onCheckedChange={(valeur) =>
                          basculerPortee(type, valeur === true)
                        }
                      />
                      <label
                        htmlFor={`portee-${type}`}
                        className="text-small font-medium text-neutral-950"
                      >
                        {libelle}
                      </label>
                    </div>
                    {portee ? (
                      <div className="pl-7">
                        <FormField
                          id={`portee-${type}-id`}
                          label={`Identifiant ${libelle} (facultatif)`}
                          help="Laisser vide pour couvrir tout le type."
                        >
                          <Input
                            value={portee.id}
                            onChange={(evenement) =>
                              definirIdentifiantPortee(
                                type,
                                evenement.target.value,
                              )
                            }
                            autoComplete="off"
                            placeholder="UUID de l'entité ciblée"
                          />
                        </FormField>
                      </div>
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
              className="flex items-start gap-1 text-caption text-danger-600"
            >
              <CircleAlert
                aria-hidden="true"
                className="size-4 shrink-0"
              />
              <span>{erreurs.scopes}</span>
            </p>
          ) : null}
        </section>

        <section
          aria-labelledby="role-permissions-titre"
          className="flex flex-col gap-3"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2
              id="role-permissions-titre"
              className="text-body font-semibold text-neutral-950"
            >
              Permissions de l&apos;établissement
            </h2>
            <StatusBadge tone="info" icon={Shield}>
              Portée : {resumePortee}
            </StatusBadge>
          </div>
          <p className="text-small text-neutral-700">
            Seules les permissions de tenant sont proposées : un rôle
            personnalisé ne combine jamais de permissions globales de la
            plateforme SaaS. Vous ne pouvez sélectionner que les permissions que
            vous détenez : les autres sont désactivées.
          </p>

          <FormField
            id="role-permissions-recherche"
            label="Rechercher une permission"
          >
            <Input
              value={recherche}
              onChange={(evenement) => setRecherche(evenement.target.value)}
              autoComplete="off"
              placeholder="Ex. élève, notes, paiement…"
            />
          </FormField>

          <fieldset
            id="role-permissions"
            tabIndex={-1}
            aria-describedby={
              erreurs.permissions ? "role-permissions-erreur" : undefined
            }
            className="flex flex-col gap-4"
          >
            <legend className="text-small font-medium text-neutral-700">
              Sélectionnez au moins une permission
            </legend>
            {domainesFiltres.length === 0 ? (
              <p className="text-small text-neutral-700">
                Aucune permission ne correspond à « {recherche.trim()} ».
              </p>
            ) : (
              domainesFiltres.map((groupe) => (
                <div
                  key={groupe.domaine}
                  className="flex flex-col gap-2 rounded-md border border-neutral-200 p-3"
                >
                  <p className="text-small font-semibold text-neutral-950">
                    Domaine : <code>{groupe.domaine}</code>
                  </p>
                  <ul className="flex flex-col gap-2">
                    {groupe.permissions.map((permission) => {
                      const cochee = selection.includes(permission.code);
                      const attribuable = codesAttribuables.has(
                        permission.code,
                      );
                      const verrouillee = !attribuable && !cochee;
                      return (
                        <li
                          key={permission.code}
                          className="flex flex-col gap-1"
                        >
                          <div className="flex items-start gap-3">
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
                              className="flex flex-col gap-0.5 text-small"
                            >
                              <code className="font-medium text-neutral-950">
                                {permission.code}
                              </code>
                              <span className="text-neutral-700">
                                {permission.description}
                              </span>
                            </label>
                          </div>
                          {!attribuable ? (
                            <p
                              id={`permission-${permission.code}-indice`}
                              className={`pl-7 text-caption ${
                                cochee ? "text-danger-600" : "text-neutral-700"
                              }`}
                            >
                              {cochee
                                ? "Cette permission figure dans le rôle mais vous ne la détenez pas : retirez-la pour pouvoir enregistrer."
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
              className="flex items-start gap-1 text-caption text-danger-600"
            >
              <CircleAlert
                aria-hidden="true"
                className="size-4 shrink-0"
              />
              <span>{erreurs.permissions}</span>
            </p>
          ) : null}
        </section>

        <section
          aria-labelledby="role-selection-titre"
          data-slot="permissions-selectionnees"
          className="flex flex-col gap-2 rounded-md border border-brand-700 bg-brand-50 p-4"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2
              id="role-selection-titre"
              className="text-body font-semibold text-neutral-950"
            >
              Permissions sélectionnées ({selectionTriee.length})
            </h2>
            <StatusBadge tone="info" icon={Shield}>
              Portée : {resumePortee}
            </StatusBadge>
          </div>
          {selectionTriee.length === 0 ? (
            <p className="text-small text-neutral-700">
              Aucune permission sélectionnée pour l&apos;instant.
            </p>
          ) : (
            <ul className="flex flex-col gap-1">
              {selectionTriee.map((codePermission) => (
                <li
                  key={codePermission}
                  className="flex flex-wrap items-baseline gap-2 text-small text-neutral-950"
                >
                  <code className="font-medium">{codePermission}</code>
                  <span className="text-caption text-neutral-700">
                    {descriptionsParCode.get(codePermission) ??
                      "Permission sélectionnée"}
                  </span>
                  <span className="text-caption text-neutral-700">
                    — Portée : {resumePortee}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </section>

        <div className="flex flex-col gap-2">
          <Button
            type="submit"
            className="w-full"
            loading={enregistrement}
            loadingText="Enregistrement…"
          >
            {enCreation ? "Créer le rôle" : "Enregistrer les modifications"}
          </Button>
        </div>
      </form>

      {roleExistant ? (
        <section
          aria-labelledby="role-cycle-titre"
          className="flex flex-col gap-3 rounded-md border border-neutral-200 bg-neutral-50 p-4"
        >
          <h2
            id="role-cycle-titre"
            className="text-body font-semibold text-neutral-950"
          >
            Cycle de vie du rôle
          </h2>
          <p className="text-small text-neutral-700">
            {roleExistant.used
              ? `Ce rôle est utilisé (${roleExistant.used_count}). Vous pouvez le désactiver ou le réactiver à tout moment ; sa suppression exige la saisie exacte de son code.`
              : "Ce rôle n'est utilisé par aucun utilisateur. La désactivation suspend ses accès sans le supprimer ; la suppression est irréversible."}
          </p>
          <div className="flex flex-col gap-2">
            <Button
              type="button"
              variant="secondary"
              className="w-full"
              loading={enBascule}
              loadingText={
                roleExistant.active ? "Désactivation…" : "Activation…"
              }
              onClick={() => {
                void basculerActivation();
              }}
            >
              <Power aria-hidden="true" className="size-4" />
              {roleExistant.active
                ? "Désactiver le rôle"
                : "Activer le rôle"}
            </Button>
            <Button
              type="button"
              variant="destructive"
              className="w-full"
              onClick={ouvrirSuppression}
            >
              <Trash2 aria-hidden="true" className="size-4" />
              Supprimer le rôle
            </Button>
          </div>
        </section>
      ) : null}

      <Button
        type="button"
        variant="secondary"
        className="w-full"
        onClick={() => naviguerVers("/roles/personnalises")}
      >
        Retour aux rôles personnalisés
      </Button>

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
    </div>
  );
}
