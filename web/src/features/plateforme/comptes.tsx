"use client";

/**
 * Comptes de la plateforme (FR-SAAS-011) : qui peut l'administrer ou tenir ses comptes.
 * Donner ou retirer un rôle demande de confirmer son identité, et prévient la personne.
 */

import * as React from "react";
import { History, Plus, UserMinus, UserSearch } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampChoix,
  ChampTexte,
  ChampZoneTexte,
  Formulaire,
  choixRequis,
  useFormulaire,
} from "@/components/formulaire";
import { Alerte } from "@/components/patterns/alerte";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { MenuActions } from "@/components/patterns/menu-actions";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { motifRequis } from "@/features/abonnements/fiche-abonnement";
import { STATUTS_ABONNEMENT } from "@/features/abonnements/types";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import {
  CHEMIN_COMPTES,
  ROLES_PLATEFORME,
  type ComptePlateforme,
  type RolePlateforme,
} from "@/features/plateforme/donnees";
import { useEcriture } from "@/lib/api/requetes";
import { formatDate, formatDateHeure } from "@/lib/format";

type Reponse = { account: ComptePlateforme; email_sent: boolean };
/** Ce qui vient d'être fait, et si la personne en a été prévenue. */
type Issue = { titre: string; prevenue: boolean };

const ROLES = Object.keys(ROLES_PLATEFORME) as RolePlateforme[];

const schemaOctroi = z.object({
  email: z.email("Indiquez une adresse e-mail valide."),
  role: choixRequis("Choisissez le rôle."),
  reason: motifRequis,
});

type Confirmer = <T>(appel: () => Promise<T>) => Promise<T>;

function FormulaireOctroi({
  confirmer,
  surFin,
  surIssue,
}: {
  confirmer: Confirmer;
  surFin: () => void;
  surIssue: (issue: Issue) => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaOctroi,
    valeurs: { email: "", role: "", reason: "" },
  });
  const donner = useEcriture<z.output<typeof schemaOctroi>, Reponse>({
    chemin: CHEMIN_COMPTES,
    invalide: [CHEMIN_COMPTES],
    apresSucces: ({ account, email_sent }, { role }) => {
      surIssue({
        titre: `${account.email} est ${ROLES_PLATEFORME[role as RolePlateforme].libelle.toLowerCase()}.`,
        prevenue: email_sent,
      });
      surFin();
    },
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={(saisie) => confirmer(() => donner.mutateAsync(saisie))}
    >
      <ChampTexte
        nom="email"
        libelle="Adresse e-mail"
        type="email"
        aide="Un compte existant garde son mot de passe et ses écoles. Sinon, un compte est créé et la personne reçoit un lien pour choisir son mot de passe."
        maxLength={254}
      />
      <ChampChoix
        nom="role"
        libelle="Rôle"
        options={ROLES.map((role) => ({
          valeur: role,
          libelle: ROLES_PLATEFORME[role].libelle,
        }))}
      />
      <ul className="flex flex-col gap-1.5 text-small text-texte-2">
        {ROLES.map((role) => (
          <li key={role}>
            <span className="font-semibold text-texte-1">
              {ROLES_PLATEFORME[role].libelle} :
            </span>{" "}
            {ROLES_PLATEFORME[role].pouvoir}
          </li>
        ))}
      </ul>
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        lignes={2}
        aide="Inscrit au journal de la plateforme."
      />
      <ActionsFormulaire libelle="Donner l'accès" surAnnulation={surFin} />
    </Formulaire>
  );
}

const schemaRetrait = z.object({ reason: motifRequis });

type ARetirer = { compte: ComptePlateforme; role: RolePlateforme };

function FormulaireRetrait({
  cible: { compte, role },
  confirmer,
  surFin,
  surIssue,
}: {
  cible: ARetirer;
  confirmer: Confirmer;
  surFin: () => void;
  surIssue: (issue: Issue) => void;
}) {
  const libelle = ROLES_PLATEFORME[role].libelle.toLowerCase();
  const formulaire = useFormulaire({ schema: schemaRetrait, valeurs: { reason: "" } });
  const retirer = useEcriture<z.output<typeof schemaRetrait>, Reponse>({
    chemin: `${CHEMIN_COMPTES}/${compte.user_id}/revoke`,
    corps: ({ reason }) => ({ role, reason }),
    invalide: [CHEMIN_COMPTES],
    apresSucces: ({ email_sent }) => {
      surIssue({ titre: `${compte.email} n'est plus ${libelle}.`, prevenue: email_sent });
      surFin();
    },
  });
  return (
    <Formulaire
      formulaire={formulaire}
      surEnvoi={(saisie) => confirmer(() => retirer.mutateAsync(saisie))}
    >
      <p className="text-small text-texte-2">
        {compte.email} ne sera plus {libelle}.
        {compte.roles.length === 1 ? " Ses sessions se ferment aussitôt." : ""} Son
        compte et ses accès dans les écoles ne changent pas.
      </p>
      <ChampZoneTexte
        nom="reason"
        libelle="Motif"
        lignes={3}
        aide="Inscrit au journal de la plateforme."
      />
      <ActionsFormulaire libelle="Retirer le rôle" surAnnulation={surFin} />
    </Formulaire>
  );
}

function DerniereConnexion({ compte }: { compte: ComptePlateforme }) {
  if (compte.status !== "active") {
    return (
      <Statut ton="danger" icone={STATUTS_ABONNEMENT.suspended.icone}>
        Compte désactivé
      </Statut>
    );
  }
  return compte.last_login_at ? (
    formatDateHeure(compte.last_login_at)
  ) : (
    <Statut ton="warning" icone={STATUTS_ABONNEMENT.trial.icone}>
      Jamais connecté
    </Statut>
  );
}

export function EcranComptes() {
  const [ajout, setAjout] = React.useState(false);
  const [aRetirer, setARetirer] = React.useState<ARetirer | null>(null);
  const [issue, setIssue] = React.useState<Issue | null>(null);
  const liste = useListe<ComptePlateforme>(CHEMIN_COMPTES);
  const { executer, dialogue } = useConfirmationIdentite(
    "platform.account",
    "Pour changer un accès à la plateforme, confirmez que c'est bien vous.",
  );
  return (
    <CorpsPage>
      <EntetePage
        titre="Comptes de la plateforme"
        contexte="Ces personnes voient toutes les écoles : donnez ces rôles avec retenue."
        actions={
          <Button
            onClick={() => {
              setIssue(null);
              setAjout(true);
            }}
          >
            <Plus aria-hidden="true" className="size-4.5" />
            Donner un accès
          </Button>
        }
      />
      {issue ? (
        <Alerte
          ton={issue.prevenue ? "succes" : "attention"}
          titre={issue.titre}
        >
          {issue.prevenue
            ? "Un e-mail vient de lui être envoyé."
            : "L'e-mail n'a pas pu partir : prévenez cette personne vous-même. Sans mot de passe, elle en demande un depuis la page de connexion, avec « Mot de passe oublié »."}
        </Alerte>
      ) : null}
      <TableauListe
        liste={liste}
        legende="Comptes de la plateforme"
        entite={{ singulier: "compte", pluriel: "comptes" }}
        cle={(compte) => compte.user_id}
        colonnes={[
          {
            cle: "email",
            titre: "Adresse",
            rendu: (compte) => (
              <span className="font-medium break-all">
                {compte.email}
                {compte.mine ? (
                  <span className="font-normal text-texte-2"> (vous)</span>
                ) : null}
              </span>
            ),
          },
          {
            cle: "roles",
            titre: "Rôle",
            rendu: (compte) =>
              compte.roles.map(({ code }) => ROLES_PLATEFORME[code].libelle).join(", "),
          },
          {
            cle: "depuis",
            titre: "Donné par",
            mobile: "precision",
            rendu: (compte) => (
              <span className="flex flex-col">
                {compte.roles.map(({ code, granted_at, granted_by }) => (
                  <span key={code}>
                    {granted_by ?? "l'exploitation"}, le {formatDate(granted_at)}
                  </span>
                ))}
              </span>
            ),
          },
          {
            cle: "mfa",
            titre: "Second facteur",
            mobile: "precision",
            rendu: (compte) => (compte.mfa_enabled ? "Actif" : "À activer"),
          },
          {
            cle: "last_login_at",
            titre: "Dernière connexion",
            mobile: "valeur",
            rendu: (compte) => <DerniereConnexion compte={compte} />,
          },
        ]}
        actions={(compte) => (
          <MenuActions
            libelle={`Actions pour ${compte.email}`}
            actions={[
              {
                libelle: "Voir ses actes au journal",
                icone: History,
                href: `/plateforme/journal?actor_user_id=${compte.user_id}`,
              },
              {
                libelle: "Voir ce qui le concerne",
                icone: UserSearch,
                href: `/plateforme/journal?target_user_id=${compte.user_id}`,
              },
              // Personne ne se retire soi-même : un autre administrateur le fait.
              ...(compte.mine ? [] : compte.roles).map(({ code }) => ({
                libelle: `Retirer le rôle ${ROLES_PLATEFORME[code].libelle.toLowerCase()}`,
                icone: UserMinus,
                destructive: true,
                surChoix: () => {
                  setIssue(null);
                  setARetirer({ compte, role: code });
                },
              })),
            ]}
          />
        )}
      />
      <Sheet open={ajout} onOpenChange={setAjout}>
        <SheetContent titre="Donner un accès à la plateforme">
          <FormulaireOctroi
            confirmer={executer}
            surFin={() => setAjout(false)}
            surIssue={setIssue}
          />
        </SheetContent>
      </Sheet>
      <Sheet
        open={aRetirer !== null}
        onOpenChange={(ouvert) => !ouvert && setARetirer(null)}
      >
        <SheetContent titre="Retirer un rôle">
          {aRetirer ? (
            <FormulaireRetrait
              cible={aRetirer}
              confirmer={executer}
              surFin={() => setARetirer(null)}
              surIssue={setIssue}
            />
          ) : null}
        </SheetContent>
      </Sheet>
      {dialogue}
    </CorpsPage>
  );
}
