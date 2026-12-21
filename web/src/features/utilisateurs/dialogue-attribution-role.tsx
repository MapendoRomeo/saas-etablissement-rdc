"use client";

import * as React from "react";
import { CircleAlert, Shield, UserPlus } from "lucide-react";
import { ErrorState } from "@/components/patterns/error-state";
import { FormField } from "@/components/patterns/form-field";
import { StatusBadge } from "@/components/patterns/status-badge";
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
  attribuerRoleUtilisateur,
  type RoleAttribution,
  type SaisieAttributionRole,
  type Utilisateur,
} from "@/lib/api/utilisateurs";
import {
  decrirePortee,
  estIdentifiantUuid,
  LIBELLES_TYPE_PORTEE,
  libellePortee,
  TYPES_PORTEE,
  type PorteeRole,
  type TypePortee,
} from "@/lib/roles/portee";
import { messageErreurAttributionRole } from "@/features/utilisateurs/messages-utilisateurs";

/**
 * Dialogue d'attribution d'un rôle avec portée (US-03-06, FR-IAM-003,
 * FR-IAM-007, FR-IAM-009, UX-IAM-06).
 *
 * Le catalogue propose les rôles système et les rôles personnalisés actifs de
 * l'établissement. Pour un rôle de portée Établissement, la portée attribuée
 * est soit « Établissement », soit restreinte à un type de cible (école,
 * campus, niveau, grade, section, classe) avec identifiant UUID facultatif.
 * Pour un rôle personnalisé à portée restreinte, seules les cibles couvertes
 * par le rôle sont proposées (au moins une). L'API reste seule juge de
 * l'anti-escalade, de l'applicabilité au secondaire et des doublons ; les
 * codes d'erreur stables sont traduits localement, sans message brut serveur.
 * Le dialogue se remonte à chaque ouverture : la saisie repart à zéro et le
 * catalogue est rechargé.
 */

type OptionRole = {
  cle: string;
  kind: "system" | "custom";
  customRoleId: string | null;
  code: string;
  name: string;
  description: string;
  secondaryOnly: boolean;
  /** Portée du rôle : vide = Établissement. */
  scopesRole: PorteeRole[];
};

type EtatCatalogue =
  | { phase: "chargement" }
  | { phase: "pret"; options: OptionRole[] }
  | { phase: "interdit" }
  | { phase: "panne"; requestId?: string };

type ModePortee = "etablissement" | "restreinte";

type Erreurs = {
  role?: string;
  scopes?: string;
  idCible?: string;
  general?: string;
};

export type DialogueAttributionRoleProps = {
  open: boolean;
  onOpenChange: (ouvert: boolean) => void;
  utilisateur: Utilisateur;
  /** Code de rôle présélectionné depuis `?role=…` (UX-IAM-06). */
  roleInitial?: string;
  onAttribution: (attribution: RoleAttribution) => void;
  onSessionExpiree: () => void;
};

function clePortee(portee: PorteeRole): string {
  return `${portee.type}:${portee.id ?? ""}`;
}

export function DialogueAttributionRole({
  open,
  onOpenChange,
  utilisateur,
  roleInitial,
  onAttribution,
  onSessionExpiree,
}: DialogueAttributionRoleProps) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>Attribuer un rôle</DialogTitle>
          <DialogDescription>
            Choisissez le rôle et la portée attribués à{" "}
            <span className="font-medium text-neutral-950">
              {utilisateur.email}
            </span>
            . L&apos;attribution prend effet immédiatement, sans attendre
            l&apos;expiration du jeton, et est enregistrée dans le journal
            d&apos;audit.
          </DialogDescription>
        </DialogHeader>
        <FormulaireAttribution
          utilisateur={utilisateur}
          roleInitial={roleInitial}
          onAttribution={onAttribution}
          onSessionExpiree={onSessionExpiree}
          onAnnuler={() => onOpenChange(false)}
        />
      </DialogContent>
    </Dialog>
  );
}

function FormulaireAttribution({
  utilisateur,
  roleInitial,
  onAttribution,
  onSessionExpiree,
  onAnnuler,
}: {
  utilisateur: Utilisateur;
  roleInitial?: string;
  onAttribution: (attribution: RoleAttribution) => void;
  onSessionExpiree: () => void;
  onAnnuler: () => void;
}) {
  const [etatCatalogue, setEtatCatalogue] = React.useState<EtatCatalogue>({
    phase: "chargement",
  });
  const [cleRole, setCleRole] = React.useState("");
  const [modePortee, setModePortee] =
    React.useState<ModePortee>("etablissement");
  const [typeCible, setTypeCible] = React.useState<TypePortee>("class");
  const [idCible, setIdCible] = React.useState("");
  const [scopesSelectionnees, setScopesSelectionnees] = React.useState<
    string[]
  >([]);
  const [erreurs, setErreurs] = React.useState<Erreurs>({});
  const [envoi, setEnvoi] = React.useState(false);
  const lanceRef = React.useRef(false);

  const chargerCatalogue = React.useCallback(async () => {
    setEtatCatalogue({ phase: "chargement" });
    const systeme = await listerRolesSysteme();
    if (!systeme.ok) {
      if (systeme.code === "SESSION_INVALID") {
        onSessionExpiree();
        return;
      }
      if (systeme.code === "FORBIDDEN") {
        setEtatCatalogue({ phase: "interdit" });
        return;
      }
      setEtatCatalogue({ phase: "panne", requestId: systeme.requestId });
      return;
    }
    const options: OptionRole[] = systeme.donnees.map((role) => ({
      cle: `system:${role.code}`,
      kind: "system",
      customRoleId: null,
      code: role.code,
      name: role.name,
      description: role.description,
      secondaryOnly: role.secondary_only,
      scopesRole: [],
    }));
    // Les rôles personnalisés actifs complètent le catalogue ; un refus ou
    // une panne de ce catalogue secondaire ne bloque pas l'attribution d'un
    // rôle système (défense en profondeur : l'API valide le rôle de toute
    // façon).
    const personnalises = await listerRolesPersonnalises();
    if (personnalises.ok) {
      for (const role of personnalises.donnees) {
        if (!role.active) continue;
        if (options.some((existant) => existant.code === role.code)) continue;
        options.push({
          cle: `custom:${role.id}`,
          kind: "custom",
          customRoleId: role.id,
          code: role.code,
          name: role.name,
          description: role.description,
          secondaryOnly: false,
          scopesRole: role.scopes,
        });
      }
    } else if (personnalises.code === "SESSION_INVALID") {
      onSessionExpiree();
      return;
    }
    setEtatCatalogue({ phase: "pret", options });
    const souhaite = roleInitial?.trim() ?? "";
    if (souhaite !== "") {
      const trouve = options.find((option) => option.code === souhaite);
      if (trouve) {
        setCleRole(trouve.cle);
        setScopesSelectionnees(
          trouve.scopesRole.length > 0
            ? trouve.scopesRole.map(clePortee)
            : [],
        );
      }
    }
  }, [onSessionExpiree, roleInitial]);

  React.useEffect(() => {
    if (lanceRef.current) return;
    lanceRef.current = true;
    void chargerCatalogue();
  }, [chargerCatalogue]);

  const roleChoisi =
    etatCatalogue.phase === "pret"
      ? (etatCatalogue.options.find((option) => option.cle === cleRole) ?? null)
      : null;

  function choisirRole(cle: string) {
    setCleRole(cle);
    const option =
      etatCatalogue.phase === "pret"
        ? (etatCatalogue.options.find((candidat) => candidat.cle === cle) ??
          null)
        : null;
    setScopesSelectionnees(
      option && option.scopesRole.length > 0
        ? option.scopesRole.map(clePortee)
        : [],
    );
    setModePortee("etablissement");
    setIdCible("");
    setErreurs((precedent) => ({
      ...precedent,
      role: undefined,
      scopes: undefined,
      idCible: undefined,
      general: undefined,
    }));
  }

  function basculerScope(portee: PorteeRole, coche: boolean) {
    const cle = clePortee(portee);
    setScopesSelectionnees((precedentes) => {
      if (coche) {
        return precedentes.includes(cle) ? precedentes : [...precedentes, cle];
      }
      return precedentes.filter((element) => element !== cle);
    });
    setErreurs((precedent) => ({
      ...precedent,
      scopes: undefined,
      general: undefined,
    }));
  }

  const idCibleNettoye = idCible.trim();
  const idCibleValide =
    idCibleNettoye === "" || estIdentifiantUuid(idCibleNettoye);
  let porteeAnnoncee = "—";
  if (roleChoisi) {
    if (roleChoisi.scopesRole.length > 0) {
      const retenues = roleChoisi.scopesRole.filter((portee) =>
        scopesSelectionnees.includes(clePortee(portee)),
      );
      porteeAnnoncee =
        retenues.length > 0
          ? decrirePortee(retenues)
          : "Aucune cible sélectionnée";
    } else if (modePortee === "etablissement") {
      porteeAnnoncee = "Établissement";
    } else {
      porteeAnnoncee = decrirePortee([
        {
          type: typeCible,
          id: idCibleValide && idCibleNettoye !== "" ? idCibleNettoye : null,
        },
      ]);
    }
  }

  async function soumettre(evenement: React.FormEvent<HTMLFormElement>) {
    evenement.preventDefault();
    if (envoi) return;
    const prochaines: Erreurs = {};
    if (!roleChoisi) {
      prochaines.role = "Choisissez un rôle à attribuer.";
    }
    let scopes: PorteeRole[] = [];
    if (roleChoisi) {
      if (roleChoisi.scopesRole.length > 0) {
        scopes = roleChoisi.scopesRole.filter((portee) =>
          scopesSelectionnees.includes(clePortee(portee)),
        );
        if (scopes.length === 0) {
          prochaines.scopes =
            "Sélectionnez au moins une cible couverte par le rôle.";
        }
      } else if (modePortee === "restreinte") {
        if (!idCibleValide) {
          prochaines.idCible =
            "Saisissez un identifiant UUID ou laissez vide pour cibler tout le type.";
        } else {
          scopes = [
            {
              type: typeCible,
              id: idCibleNettoye === "" ? null : idCibleNettoye,
            },
          ];
        }
      }
    }
    setErreurs(prochaines);
    if (Object.keys(prochaines).length > 0 || !roleChoisi) return;

    const scopesEnvoyes = scopes.length > 0 ? { scopes } : {};
    const saisie: SaisieAttributionRole =
      roleChoisi.kind === "system"
        ? { role_code: roleChoisi.code, ...scopesEnvoyes }
        : {
            custom_role_id: roleChoisi.customRoleId as string,
            ...scopesEnvoyes,
          };

    setEnvoi(true);
    try {
      const resultat = await attribuerRoleUtilisateur(utilisateur.id, saisie);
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
      <p role="status" className="text-small text-neutral-700">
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

  const { options } = etatCatalogue;

  return (
    <form
      noValidate
      onSubmit={(evenement) => {
        void soumettre(evenement);
      }}
      className="flex flex-col gap-4"
    >
      <FormField
        id="attribution-role"
        label="Rôle"
        required
        error={erreurs.role}
        help="Rôles système et rôles personnalisés actifs de l'établissement."
      >
        {(controlProps) => (
          <Select
            value={cleRole === "" ? undefined : cleRole}
            onValueChange={choisirRole}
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
              {options.map((option) => (
                <SelectItem key={option.cle} value={option.cle}>
                  {option.name} ({option.code})
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      </FormField>

      {roleChoisi ? (
        <section
          aria-labelledby="attribution-portee-titre"
          className="flex flex-col gap-3 rounded-md border border-neutral-200 bg-neutral-50 p-4"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h2
              id="attribution-portee-titre"
              className="text-body font-semibold text-neutral-950"
            >
              Portée de l&apos;attribution
            </h2>
            <StatusBadge tone="info" icon={Shield}>
              Portée du rôle : {decrirePortee(roleChoisi.scopesRole)}
            </StatusBadge>
          </div>
          <p className="text-caption text-neutral-700">
            {roleChoisi.description}
          </p>
          {roleChoisi.secondaryOnly ? (
            <p className="text-caption text-warning-600">
              Rôle réservé au secondaire : l&apos;attribution est refusée tant
              que l&apos;établissement n&apos;a pas de niveau secondaire
              activé.
            </p>
          ) : null}

          {roleChoisi.scopesRole.length > 0 ? (
            <fieldset className="flex flex-col gap-2">
              <legend className="text-small font-medium text-neutral-700">
                Cibles couvertes (dans la limite de la portée du rôle)
              </legend>
              <ul className="flex flex-col gap-2">
                {roleChoisi.scopesRole.map((portee) => {
                  const cle = clePortee(portee);
                  const idCase = `attribution-scope-${portee.type}-${portee.id ?? "tout"}`;
                  return (
                    <li key={cle} className="flex items-start gap-3">
                      <Checkbox
                        id={idCase}
                        checked={scopesSelectionnees.includes(cle)}
                        onCheckedChange={(valeur) =>
                          basculerScope(portee, valeur === true)
                        }
                      />
                      <label
                        htmlFor={idCase}
                        className="text-small font-medium text-neutral-950"
                      >
                        {libellePortee(portee)}
                      </label>
                    </li>
                  );
                })}
              </ul>
              {erreurs.scopes ? (
                <p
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
            </fieldset>
          ) : (
            <>
              <FormField
                id="attribution-mode-portee"
                label="Portée"
                required
                help="Par défaut, le rôle couvre tout l'établissement ; une portée restreinte limite l'attribution à un type de cible, éventuellement une entité précise."
              >
                {(controlProps) => (
                  <Select
                    value={modePortee}
                    onValueChange={(valeur) => {
                      setModePortee(valeur as ModePortee);
                      setIdCible("");
                      setErreurs((precedent) => ({
                        ...precedent,
                        idCible: undefined,
                        general: undefined,
                      }));
                    }}
                  >
                    <SelectTrigger
                      id={controlProps.id}
                      aria-invalid={controlProps["aria-invalid"]}
                      aria-describedby={controlProps["aria-describedby"]}
                    >
                      <SelectValue />
                    </SelectTrigger>
                    <SelectContent>
                      <SelectItem value="etablissement">
                        Établissement (toute l&apos;école)
                      </SelectItem>
                      <SelectItem value="restreinte">
                        Portée restreinte (type de cible)
                      </SelectItem>
                    </SelectContent>
                  </Select>
                )}
              </FormField>
              {modePortee === "restreinte" ? (
                <>
                  <FormField
                    id="attribution-type-cible"
                    label="Type de cible"
                    required
                  >
                    {(controlProps) => (
                      <Select
                        value={typeCible}
                        onValueChange={(valeur) => {
                          setTypeCible(valeur as TypePortee);
                          setErreurs((precedent) => ({
                            ...precedent,
                            general: undefined,
                          }));
                        }}
                      >
                        <SelectTrigger
                          id={controlProps.id}
                          aria-invalid={controlProps["aria-invalid"]}
                          aria-describedby={controlProps["aria-describedby"]}
                        >
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          {TYPES_PORTEE.map((type) => (
                            <SelectItem key={type} value={type}>
                              {LIBELLES_TYPE_PORTEE[type]}
                            </SelectItem>
                          ))}
                        </SelectContent>
                      </Select>
                    )}
                  </FormField>
                  <FormField
                    id="attribution-id-cible"
                    label="Identifiant de la cible (facultatif)"
                    error={erreurs.idCible}
                    help="Laissez vide pour cibler toutes les entités de ce type ; sinon saisissez l'identifiant UUID de l'entité."
                  >
                    <Input
                      value={idCible}
                      onChange={(evenement) => {
                        setIdCible(evenement.target.value);
                        setErreurs((precedent) => ({
                          ...precedent,
                          idCible: undefined,
                          general: undefined,
                        }));
                      }}
                      autoComplete="off"
                      placeholder="Laisser vide pour tout le type"
                    />
                  </FormField>
                </>
              ) : null}
            </>
          )}

          <dl className="flex flex-col gap-1 text-caption text-neutral-700">
            <div className="flex flex-wrap gap-1">
              <dt className="font-medium text-neutral-950">Bénéficiaire :</dt>
              <dd className="break-words">{utilisateur.email}</dd>
            </div>
            <div className="flex flex-wrap gap-1">
              <dt className="font-medium text-neutral-950">Rôle :</dt>
              <dd>
                {roleChoisi.name} ({roleChoisi.code})
              </dd>
            </div>
            <div className="flex flex-wrap gap-1">
              <dt className="font-medium text-neutral-950">
                Portée attribuée :
              </dt>
              <dd>{porteeAnnoncee}</dd>
            </div>
          </dl>
          <p className="text-caption text-neutral-700">
            Effet immédiat : le membre accède aux nouveaux droits sans attendre
            l&apos;expiration de son jeton. L&apos;attribution est enregistrée
            dans le journal d&apos;audit avec l&apos;auteur, le rôle et la
            portée.
          </p>
        </section>
      ) : null}

      {erreurs.general ? (
        <p
          role="alert"
          className="flex items-start gap-2 rounded-md border border-danger-600 bg-danger-bg px-3 py-2 text-small text-danger-600"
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
        <Button type="submit" loading={envoi} loadingText="Attribution…">
          <UserPlus aria-hidden="true" className="size-4" />
          Attribuer le rôle
        </Button>
      </DialogFooter>
    </form>
  );
}
